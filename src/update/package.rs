// Which copy may update itself, and fetching a release that is safe to install.

use super::{Source, Version, MAX_DOWNLOAD};
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time::timeout};

// Where the executable sits inside MuxRoost.app.
const APP_EXECUTABLE: &str = "Contents/MacOS/muxroost";

// The copy that install.sh created, which is the only one an update may replace.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Installed {
    // The executable on Linux, the .app directory on macOS.
    pub path: PathBuf,
    pub app: bool,
    // The executable as it was when this copy started.
    identity: Identity,
}

// Device, inode and modification time. The time catches a file rewritten in place.
type Identity = (u64, u64, i64, i64);

fn identity(path: &Path) -> Option<Identity> {
    let file = fs::metadata(path).ok()?;
    Some((file.dev(), file.ino(), file.mtime(), file.mtime_nsec()))
}

pub(super) fn executable_in(path: &Path, app: bool) -> PathBuf {
    if app {
        path.join(APP_EXECUTABLE)
    } else {
        path.to_path_buf()
    }
}

impl Installed {
    pub(crate) fn executable(&self) -> PathBuf {
        executable_in(&self.path, self.app)
    }
}

// The release archive for this system, if one is published.
pub(crate) fn asset(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("muxroost-Linux-x86_64"),
        ("macos", _) => Some("muxroost-Darwin-universal"),
        _ => None,
    }
}

// Call once, at startup: the file found then is what later checks compare against.
pub(crate) fn installed(exe: &Path, home: &Path, os: &str, arch: &str) -> Option<Installed> {
    asset(os, arch)?;
    let app = os == "macos";
    let location = home.join(if app {
        "Applications/MuxRoost.app"
    } else {
        ".local/bin/muxroost"
    });
    let executable = executable_in(&location, app);
    // A link there belongs to someone's own setup, such as a development build.
    let real = |path: &Path| fs::symlink_metadata(path).is_ok_and(|m| !m.is_symlink());
    if !real(&location)
        || !real(&executable)
        || fs::canonicalize(exe).ok()? != fs::canonicalize(&executable).ok()?
    {
        return None;
    }
    let identity = identity(&executable)?;
    let path = fs::canonicalize(location).ok()?;
    Some(Installed {
        path,
        app,
        identity,
    })
}

// Linux marks a replaced executable "(deleted)", so it no longer resolves. macOS
// keeps reporting the launch path, so the file found there must also be unchanged.
pub(crate) fn still_running_from(installed: &Installed, exe: &Path) -> Result<(), String> {
    let executable = installed.executable();
    if fs::canonicalize(exe).is_ok_and(|exe| exe == executable)
        && identity(&executable) == Some(installed.identity)
    {
        Ok(())
    } else {
        Err("MuxRoost was replaced while running. Quit and reopen it.".into())
    }
}

// A release that passed every check, extracted and ready to install.
pub(crate) struct Package {
    pub dir: PathBuf,
    // Says which release was checked. Only tests read it back.
    #[cfg_attr(not(all(test, target_os = "linux")), allow(dead_code))]
    pub version: Version,
}

// `work` must be an empty private directory on a filesystem that allows execution.
// Nothing from the download runs until its checksum and contents have passed.
pub(crate) async fn fetch(
    source: &Source,
    version: Version,
    asset: &str,
    work: &Path,
) -> Result<Package, String> {
    let name = format!("{asset}.tar.gz");
    let archive = work.join(&name);
    let checksum = work.join(format!("{name}.sha256"));
    let url = format!("{}/download/v{version}/{name}", source.releases);
    for (url, file) in [(format!("{url}.sha256"), &checksum), (url, &archive)] {
        let mut curl = source.download();
        curl.arg("--output").arg(file).arg(url);
        run(curl, 600)
            .await
            // Older curl only enforces its own limit when the server states the size.
            .filter(|_| fs::metadata(file).is_ok_and(|m| m.len() <= MAX_DOWNLOAD))
            .ok_or("Could not download the update")?;
    }
    verify_checksum(&checksum, &archive, &name)
        .await
        .ok_or("The download does not match its checksum")?;
    extract(&archive, asset, work)
        .await
        .ok_or("The package contains unexpected files")?;
    let dir = work.join(asset);
    try_run(&dir, version)
        .await
        .ok_or("The new version cannot run on this computer")?;
    Ok(Package { dir, version })
}

// Every child gets no input, a time limit, and is killed if the caller gives up.
// Returns its output only if it succeeded.
async fn run(mut command: Command, seconds: u64) -> Option<Vec<u8>> {
    command.stdin(Stdio::null()).kill_on_drop(true);
    let output = timeout(Duration::from_secs(seconds), command.output());
    let output = output.await.ok()?.ok()?;
    output.status.success().then_some(output.stdout)
}

async fn verify_checksum(checksum: &Path, archive: &Path, name: &str) -> Option<()> {
    let text = fs::read_to_string(checksum).ok()?;
    let line = text.strip_suffix('\n').unwrap_or(&text);
    let digest = line.strip_suffix(name)?.strip_suffix("  ")?;
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if digest.len() != 64 || !digest.bytes().all(hex) {
        return None;
    }
    let mut command = if cfg!(target_os = "macos") {
        let mut shasum = Command::new("shasum");
        shasum.args(["-a", "256"]);
        shasum
    } else {
        Command::new("sha256sum")
    };
    command.arg(archive);
    let output = run(command, 60).await?;
    // Both tools print the digest, then the file name.
    output
        .starts_with(format!("{digest} ").as_bytes())
        .then_some(())
}

async fn extract(archive: &Path, asset: &str, work: &Path) -> Option<()> {
    // The C locale and no TAR_OPTIONS keep the listings in the form we check.
    let tar = |mode: &str| {
        let mut command = Command::new("tar");
        command.env("LC_ALL", "C").env_remove("TAR_OPTIONS");
        command.arg(mode).arg(archive);
        command
    };
    let names = String::from_utf8(run(tar("-tzf"), 60).await?).ok()?;
    let verbose = String::from_utf8(run(tar("-tvzf"), 60).await?).ok()?;
    if !safe_listing(&names, &verbose, asset) {
        return None;
    }
    let mut command = tar("-xzf");
    command.arg("-C").arg(work);
    run(command, 60).await.map(drop)
}

// Accepts only plain files and directories under `asset/`.
fn safe_listing(names: &str, verbose: &str, asset: &str) -> bool {
    let top = format!("{asset}/");
    // tar escapes control characters with a backslash; no real file needs one.
    let inside = |name: &str| {
        name.starts_with(&top)
            && !name.contains('\\')
            && !Path::new(name)
                .components()
                .any(|c| c == Component::ParentDir)
    };
    // The first letter is the type. Hard links can also be listed as files.
    let plain = |line: &str| line.starts_with(['-', 'd']) && !line.contains(" link to ");
    !names.is_empty()
        && !verbose.is_empty()
        && names.lines().all(inside)
        && verbose.lines().all(plain)
}

// Catches a build that cannot start here, such as one needing a newer glibc.
async fn try_run(dir: &Path, version: Version) -> Option<()> {
    let executable = if cfg!(target_os = "macos") {
        dir.join("MuxRoost.app").join(APP_EXECUTABLE)
    } else {
        dir.join("muxroost")
    };
    let mut command = Command::new(executable);
    command.arg("--version");
    let output = run(command, 10).await?;
    (output.trim_ascii_end() == format!("muxroost {version}").as_bytes()).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::tests::Fixture;
    use std::{fs, os::unix::fs::symlink, time::SystemTime};

    const ASSET: &str = "muxroost-Linux-x86_64";
    const VERSION: Version = Version(9, 0, 0);
    const MISMATCH: &str = "The download does not match its checksum";
    #[cfg(target_os = "linux")]
    const UNEXPECTED: &str = "The package contains unexpected files";

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "program").unwrap();
    }

    // Builds a fake release of the given kind, then fetches it into an empty directory.
    #[cfg(target_os = "linux")]
    async fn fetch_kind(fixture: &Fixture, kind: &str) -> Result<Package, String> {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/update/fixture.sh");
        let built = std::process::Command::new("sh")
            .arg(script)
            .arg(&fixture.dir)
            .args([&VERSION.to_string(), kind])
            .status()
            .unwrap();
        assert!(built.success(), "{kind}");
        let work = fixture.dir.join("work");
        fs::create_dir(&work).unwrap();
        fetch(&fixture.source, VERSION, ASSET, &work).await
    }

    #[test]
    fn packages_exist_only_for_supported_systems() {
        assert_eq!(asset("linux", "x86_64"), Some(ASSET));
        for arch in ["x86_64", "aarch64"] {
            assert_eq!(asset("macos", arch), Some("muxroost-Darwin-universal"));
        }
        assert_eq!(asset("linux", "aarch64"), None);
        assert_eq!(asset("freebsd", "x86_64"), None);
    }

    #[test]
    fn only_copies_made_by_the_installer_can_update() {
        let fixture = Fixture::new("installed");
        let root = fs::canonicalize(&fixture.dir).unwrap();
        let home = root.join("a home");
        let linux = |exe: &Path| installed(exe, &home, "linux", "x86_64");
        let mac = |exe: &Path| installed(exe, &home, "macos", "aarch64");

        let binary = home.join(".local/bin/muxroost");
        let development = root.join("target/release/muxroost");
        write(&development);
        assert_eq!(linux(&development), None);

        write(&binary);
        let found = linux(&binary).unwrap();
        assert_eq!((found.path.as_path(), found.app), (binary.as_path(), false));
        assert_eq!(found.executable(), binary);
        assert_eq!(linux(&development), None);
        assert_eq!(installed(&binary, &home, "linux", "aarch64"), None);

        fs::remove_file(&binary).unwrap();
        symlink(&development, &binary).unwrap();
        assert_eq!(linux(&binary), None);
        assert_eq!(linux(&development), None);

        let app = home.join("Applications/MuxRoost.app");
        let inner = app.join("Contents/MacOS/muxroost");
        write(&inner);
        let found = mac(&inner).unwrap();
        assert_eq!((found.path.as_path(), found.app), (app.as_path(), true));
        assert_eq!(found.executable(), inner);

        // A link in place of the executable, then in place of the whole app.
        fs::remove_file(&inner).unwrap();
        symlink(&development, &inner).unwrap();
        assert_eq!(mac(&inner), None);
        fs::remove_file(&inner).unwrap();
        write(&inner);
        let elsewhere = root.join("elsewhere.app");
        fs::rename(&app, &elsewhere).unwrap();
        symlink(&elsewhere, &app).unwrap();
        assert_eq!(mac(&inner), None);
    }

    #[test]
    fn a_replaced_executable_is_refused() {
        let replaced = Err("MuxRoost was replaced while running. Quit and reopen it.".to_string());
        let copy = Installed {
            path: "/home/u/.local/bin/muxroost".into(),
            app: false,
            identity: (0, 0, 0, 0),
        };
        let deleted = Path::new("/home/u/.local/bin/muxroost (deleted)");
        assert_eq!(still_running_from(&copy, deleted), replaced);

        // An unchanged copy passes.
        running_copy(&Fixture::new("running"));
    }

    // An installed copy in a temporary home, as startup would record it.
    fn running_copy(fixture: &Fixture) -> (Installed, PathBuf) {
        let home = fs::canonicalize(&fixture.dir).unwrap();
        let path = home.join(".local/bin/muxroost");
        write(&path);
        let copy = installed(&path, &home, "linux", "x86_64").unwrap();
        assert_eq!(still_running_from(&copy, &path), Ok(()));
        (copy, path)
    }

    fn set_modified(path: &Path, time: SystemTime) {
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(time).unwrap();
    }

    #[test]
    fn a_file_renamed_over_the_copy_is_refused() {
        let fixture = Fixture::new("renamed");
        let (copy, path) = running_copy(&fixture);
        let next = path.with_extension("new");
        write(&next);
        // Same contents and time, so only the file itself differs.
        set_modified(&next, fs::metadata(&path).unwrap().modified().unwrap());
        fs::rename(&next, &path).unwrap();
        assert!(still_running_from(&copy, &path).is_err());
    }

    #[test]
    fn a_copy_overwritten_in_place_is_refused() {
        let fixture = Fixture::new("overwritten");
        let (copy, path) = running_copy(&fixture);
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        fs::write(&path, "another").unwrap();
        // A nanosecond is the smallest change an installer could leave.
        set_modified(&path, before + Duration::from_nanos(1));
        assert!(still_running_from(&copy, &path).is_err());
    }

    #[tokio::test]
    async fn only_the_exact_checksum_line_is_accepted() {
        const DIGEST: &str = "1310ca2c8932dbd118668bd97442558a3e1f546b5e15c69699dfbd6024f548d8";
        let fixture = Fixture::new("lines");
        let archive = fixture.dir.join("pkg.tar.gz");
        let checksum = fixture.dir.join("pkg.tar.gz.sha256");
        write(&archive);
        let verify = |text: String| {
            fs::write(&checksum, text).unwrap();
            verify_checksum(&checksum, &archive, "pkg.tar.gz")
        };
        let good = format!("{DIGEST}  pkg.tar.gz\n");
        assert_eq!(verify(good.clone()).await, Some(()));
        for bad in [
            format!("{}  pkg.tar.gz\n", DIGEST.to_uppercase()),
            format!("{DIGEST}  other.tar.gz\n"),
            format!("{DIGEST} pkg.tar.gz\n"),
            format!("{good}{good}"),
            format!("{good}\n"),
        ] {
            assert_eq!(verify(bad.clone()).await, None, "{bad:?}");
        }
    }

    // Sparse files stand in for the payloads, so nothing this large is written.
    #[tokio::test]
    async fn oversized_downloads_are_rejected() {
        const LIMIT: u64 = 104_857_600;
        const FAILED: &str = "Could not download the update";
        let name = format!("{ASSET}.tar.gz");
        let line = format!("{:064}  {name}\n", 0);
        for (case, checksum_size, archive_size, error) in [
            ("big-checksum", Some(LIMIT + 1), 1, FAILED),
            ("big-archive", None, LIMIT + 1, FAILED),
            // Exactly the limit is allowed through to the checksum.
            ("full-archive", None, LIMIT, MISMATCH),
        ] {
            let fixture = Fixture::new(case);
            let release = fixture.dir.join(format!("v{VERSION}"));
            fs::create_dir(&release).unwrap();
            let checksum = release.join(format!("{name}.sha256"));
            fs::write(&checksum, &line).unwrap();
            if let Some(size) = checksum_size {
                let file = fs::File::options().write(true).open(&checksum).unwrap();
                file.set_len(size).unwrap();
            }
            let archive = fs::File::create(release.join(&name)).unwrap();
            archive.set_len(archive_size).unwrap();
            let work = fixture.dir.join("work");
            fs::create_dir(&work).unwrap();
            let result = fetch(&fixture.source, VERSION, ASSET, &work).await;
            assert_eq!(result.err().as_deref(), Some(error), "{case}");
        }
    }

    // Lines as GNU tar and macOS bsdtar print them.
    #[test]
    fn only_plain_files_inside_the_package_are_listed() {
        let names = "pkg/\npkg/muxroost\npkg/..notes\n";
        let gnu = "drwxr-xr-x u/g 0 2027-01-01 00:00 pkg/\n\
                   -rwxr-xr-x u/g 9 2027-01-01 00:00 pkg/muxroost\n";
        let bsd = "drwxr-xr-x  0 u      g           0 Jan  1 00:00 pkg/\n\
                   -rwxr-xr-x  0 u      g           9 Jan  1 00:00 pkg/muxroost\n";
        for verbose in [gnu, bsd] {
            assert!(safe_listing(names, verbose, "pkg"), "{verbose}");
        }
        for name in [
            "pkg",
            "other/file",
            "/pkg/file",
            "./pkg/file",
            "pkg-2/file",
            "pkg/../file",
            "pkg/a/..",
            "pkg/a\\nb",
            "",
        ] {
            let names = format!("pkg/\n{name}\n");
            assert!(!safe_listing(&names, gnu, "pkg"), "{name:?}");
        }
        for line in [
            "lrwxrwxrwx u/g 0 2027-01-01 00:00 pkg/a -> /etc",
            "hrw-r--r-- u/g 0 2027-01-01 00:00 pkg/a link to pkg/b",
            "-rw-r--r--  0 u g 0 Jan  1 00:00 pkg/a link to pkg/b",
            "crw-r--r-- u/g 1,3 2027-01-01 00:00 pkg/null",
            "prw-r--r-- u/g 0 2027-01-01 00:00 pkg/pipe",
            "",
        ] {
            assert!(!safe_listing(names, &format!("{gnu}{line}\n"), "pkg"));
        }
        assert!(!safe_listing("", gnu, "pkg"));
        assert!(!safe_listing(names, "", "pkg"));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_good_package_is_verified() {
        let fixture = Fixture::new("good");
        let package = fetch_kind(&fixture, "good").await.unwrap();
        assert_eq!(package.version, VERSION);
        assert_eq!(package.dir, fixture.dir.join("work").join(ASSET));
        assert!(package.dir.join("install.sh").is_file());
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn bad_packages_are_rejected() {
        for (kind, error, extracted) in [
            ("checksum", MISMATCH, false),
            ("partial", MISMATCH, false),
            ("outside", UNEXPECTED, false),
            ("link", UNEXPECTED, false),
            (
                "version",
                "The new version cannot run on this computer",
                true,
            ),
        ] {
            let fixture = Fixture::new(kind);
            let result = fetch_kind(&fixture, kind).await;
            assert_eq!(result.err().as_deref(), Some(error), "{kind}");
            let unpacked = fixture.dir.join("work").join(ASSET).exists();
            assert_eq!(unpacked, extracted, "{kind}");
        }
    }

    #[tokio::test]
    async fn a_missing_asset_is_explained() {
        let fixture = Fixture::new("missing");
        let result = fetch(&fixture.source, VERSION, ASSET, &fixture.dir).await;
        assert_eq!(
            result.err().as_deref(),
            Some("Could not download the update")
        );
    }
}

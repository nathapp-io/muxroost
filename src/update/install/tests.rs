use super::*;
use crate::update::{package::installed, tests::Fixture, Version};
use std::{
    ffi::OsStr,
    os::unix::{ffi::OsStringExt, fs::PermissionsExt},
};

const VERSION: Version = Version(9, 0, 0);

#[test]
fn launch_files_survive_a_restart() {
    let made = |arg: OsString| absolute_args([arg].into_iter(), Path::new("/work"));
    assert_eq!(made("hosts.toml".into()), ["/work/hosts.toml"]);
    assert_eq!(made("/etc/hosts.toml".into()), ["/etc/hosts.toml"]);
    // A file name need not be UTF-8.
    let name = OsString::from_vec(b"host\xff.toml".to_vec());
    let whole = OsString::from_vec(b"/work/host\xff.toml".to_vec());
    assert_eq!(made(name), [whole]);
}

#[test]
fn each_system_reopens_its_installed_copy() {
    let file = [OsString::from("/work/hosts.toml")];
    let check = |command: Command, program: &OsStr, args: &[&OsStr]| {
        assert_eq!(command.get_program(), program);
        assert_eq!(command.get_args().collect::<Vec<_>>(), args);
    };

    let fixture = Fixture::new("restart-linux");
    let (copy, _) = old_copy(&fixture, "linux");
    let path = copy.path.as_os_str();
    check(restart(&copy, &file), path, &["/work/hosts.toml".as_ref()]);

    let fixture = Fixture::new("restart-mac");
    let (copy, _) = old_copy(&fixture, "macos");
    let (open, new, path) = ("open".as_ref(), "-n".as_ref(), copy.path.as_os_str());
    check(restart(&copy, &[]), open, &[new, path]);
    let passed = ["--args".as_ref(), "/work/hosts.toml".as_ref()];
    check(
        restart(&copy, &file),
        open,
        &[new, path, passed[0], passed[1]],
    );
}

#[test]
fn a_stuck_tool_is_stopped_at_its_limit() {
    let sh = |script: &str| {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    };
    let limit = Duration::from_millis(200);
    assert!(succeeds_within(sh("exit 0"), limit));
    assert!(!succeeds_within(sh("exit 1"), limit));
    assert!(!succeeds_within(Command::new("/missing/tool"), limit));
    let started = Instant::now();
    assert!(!succeeds_within(sh("sleep 30 & wait"), limit));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[cfg(target_os = "linux")]
const LAUNCH_HOME: &str = "MUXROOST_TEST_LAUNCH_HOME";
// Set to leave a child running that outlives the restart's patience.
#[cfg(target_os = "linux")]
const LAUNCH_SLOW: &str = "MUXROOST_TEST_LAUNCH_SLOW";

// Runs in a process of its own, which a successful launch replaces. Only here
// may `launch` wait on any child: in the shared test process it would take
// other tests' children.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "run by the launching tests"]
// Leaving children unwaited is what this sets up.
#[allow(clippy::zombie_processes)]
fn launch_helper() {
    let Some(home) = std::env::var_os(LAUNCH_HOME).map(PathBuf::from) else {
        return;
    };
    assert!(launch(Command::new(home.join("missing"))).is_err());
    let exe = home.join(".local/bin/muxroost");
    let copy = installed(&exe, &home, "linux", "x86_64").unwrap();
    let file = OsString::from_vec(b"a host\xff.toml".to_vec());
    let args = absolute_args([file].into_iter(), Path::new("/work"));
    // Dropped without waiting, as the app leaves its helpers.
    let start = |program: &str, arg: &str| {
        let mut command = Command::new(program);
        command.arg(arg).stdout(Stdio::null()).spawn().unwrap();
    };
    if std::env::var_os(LAUNCH_SLOW).is_some() {
        start("sleep", "60");
    } else {
        start("true", "");
        thread::sleep(Duration::from_millis(200));
        start("sleep", "0.5");
    }
    let failed = launch(restart(&copy, &args));
    panic!("still running: {failed:?}");
}

// Records its process ID, arguments and children, using only shell builtins
// so that it adds no child of its own.
#[cfg(target_os = "linux")]
const REPORT: &str = r#"#!/bin/sh
{
    echo $$
    printf '%s\n' "$@"
    for stat in /proc/[0-9]*/stat; do
        read -r line 2>/dev/null < "$stat" || continue
        pid=${line%% *}
        set -- ${line##*) }
        if [ "$2" = $$ ]; then echo "child $pid $1"; fi
    done
} > "$0.ran"
"#;

// Replaces a helper process with `REPORT` and returns the helper's process ID,
// what was recorded and how long it all took.
#[cfg(target_os = "linux")]
fn launched(name: &str, slow: bool) -> (u32, Vec<u8>, Duration) {
    let fixture = Fixture::new(name);
    let (copy, places) = old_copy(&fixture, "linux");
    let script = fixture.dir.join("script");
    write(&script, REPORT);
    // Copied by another process: running a file this one may hold open can fail.
    let copied = Command::new("cp").arg(&script).arg(&copy.path).status();
    assert!(copied.unwrap().success());

    let (_, module) = module_path!().split_once("::").unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", &format!("{module}::launch_helper"), "--ignored"])
        .env(LAUNCH_HOME, &places.home)
        .stdout(Stdio::null());
    if slow {
        command.env(LAUNCH_SLOW, "1");
    }
    let started = Instant::now();
    let mut child = command.spawn().unwrap();
    let process = child.id();
    assert!(child.wait().unwrap().success());
    let took = started.elapsed();
    (
        process,
        fs::read(copy.path.with_extension("ran")).unwrap(),
        took,
    )
}

// The same process ID shows the new program took the old one's place.
#[cfg(target_os = "linux")]
fn expected(process: u32) -> Vec<u8> {
    let mut ran = format!("{process}\n").into_bytes();
    ran.extend_from_slice(b"/work/a host\xff.toml\n");
    ran
}

#[cfg(target_os = "linux")]
#[test]
fn launching_replaces_the_process_and_leaves_no_child_behind() {
    let (process, ran, _) = launched("restart-exec", false);
    assert_eq!(
        String::from_utf8_lossy(&ran),
        String::from_utf8_lossy(&expected(process))
    );
    assert_eq!(ran, expected(process));
}

#[cfg(target_os = "linux")]
#[test]
fn a_long_lived_child_only_delays_the_restart() {
    let (process, ran, took) = launched("restart-slow", true);
    let left = ran.strip_prefix(&expected(process)[..]).unwrap();
    let left = String::from_utf8_lossy(left);
    let sleeper: libc::pid_t = left.split(' ').nth(1).unwrap().parse().unwrap();
    // SAFETY: the sleeper started by the helper, which is still running.
    unsafe { libc::kill(sleeper, libc::SIGKILL) };
    assert_eq!(left.lines().count(), 1, "{left}");
    assert!(!left.trim_end().ends_with('Z'), "{left}");
    assert!(took >= Duration::from_secs(2), "{took:?}");
    assert!(took < Duration::from_secs(30), "{took:?}");
}

const OLD: &str = "#!/bin/sh\necho \"muxroost 1.0.0\"\n";
const RESTORED: &str =
    "Your previous version was restored. Quit and reopen MuxRoost before trying again.";
#[cfg(target_os = "linux")]
const UNCHANGED: &str = "The update could not be installed. Your current version is unchanged.";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

// An installed copy in a temporary home whose path has a space.
fn old_copy(fixture: &Fixture, os: &str) -> (Installed, Places) {
    let root = fs::canonicalize(&fixture.dir).unwrap();
    let home = root.join("a home");
    let exe = home.join(if os == "macos" {
        "Applications/MuxRoost.app/Contents/MacOS/muxroost"
    } else {
        ".local/bin/muxroost"
    });
    write(&exe, OLD);
    let copy = installed(&exe, &home, os, "x86_64").unwrap();
    let places = Places {
        home,
        share: None,
        data: root.join("data"),
    };
    (copy, places)
}

// A package whose installer is the given script, which `sh` only reads.
fn scripted(fixture: &Fixture, script: &str) -> Package {
    let dir = fixture.dir.join("package");
    write(&dir.join("muxroost"), "new");
    write(&dir.join("install.sh"), script);
    Package {
        dir,
        version: VERSION,
    }
}

// Builds a fake release of the given kind, then fetches it as the app would.
#[cfg(target_os = "linux")]
async fn fetched(fixture: &Fixture, kind: &str) -> Package {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/update/fixture.sh");
    let built = Command::new("sh")
        .arg(script)
        .arg(&fixture.dir)
        .args([&VERSION.to_string(), kind])
        .status()
        .unwrap();
    assert!(built.success(), "{kind}");
    let work = fixture.dir.join("work");
    fs::create_dir(&work).unwrap();
    let asset = "muxroost-Linux-x86_64";
    crate::update::package::fetch(&fixture.source, VERSION, asset, &work)
        .await
        .unwrap()
}

// Read with `sh`, since running a file another thread may hold open can fail.
#[cfg(target_os = "linux")]
fn reported(path: &Path) -> String {
    let output = Command::new("sh").arg(path).output().unwrap();
    String::from_utf8(output.stdout).unwrap()
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_update_replaces_the_program_and_keeps_a_backup() {
    let fixture = Fixture::new("install-ok");
    let (copy, places) = old_copy(&fixture, "linux");
    let package = fetched(&fixture, "ok").await;
    assert_eq!(install(&package, &copy, &places), Ok(()));
    assert_eq!(reported(&copy.path), "muxroost 9.0.0\n");
    let backup = backup_path(&copy, &places);
    assert_eq!(backup, places.data.join("previous/muxroost"));
    assert_eq!(fs::read_to_string(&backup).unwrap(), OLD);
    assert_eq!(mode(&backup), 0o755);
    assert_eq!(names(copy.path.parent().unwrap()), ["muxroost"]);
    assert_eq!(names(backup.parent().unwrap()), ["muxroost"]);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_failed_installer_restores_the_old_version() {
    for kind in ["broken-install", "wrong-install"] {
        let fixture = Fixture::new(kind);
        let (copy, places) = old_copy(&fixture, "linux");
        let package = fetched(&fixture, kind).await;
        let result = install(&package, &copy, &places);
        assert_eq!(result, Err(Error::Restored), "{kind}");
        assert_eq!(fs::read_to_string(&copy.path).unwrap(), OLD, "{kind}");
        assert_eq!(mode(&copy.path), 0o755, "{kind}");
        assert_eq!(names(copy.path.parent().unwrap()), ["muxroost"]);
        let backup = backup_path(&copy, &places);
        assert_eq!(names(backup.parent().unwrap()), ["muxroost"]);
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_installer_that_changed_nothing_leaves_the_copy_alone() {
    use std::os::unix::fs::MetadataExt;
    let fixture = Fixture::new("early-exit");
    let (copy, places) = old_copy(&fixture, "linux");
    let package = fetched(&fixture, "early-exit").await;
    let before = fs::metadata(&copy.path).unwrap().ino();
    let result = install(&package, &copy, &places);
    assert_eq!(result, Err(Error::Failed(UNCHANGED.into())));
    assert_eq!(fs::metadata(&copy.path).unwrap().ino(), before);
    assert_eq!(fs::read_to_string(&copy.path).unwrap(), OLD);
}

#[test]
fn changed_permissions_are_restored() {
    assert_eq!(Error::Restored.to_string(), RESTORED);
    let fixture = Fixture::new("permissions");
    let (copy, places) = old_copy(&fixture, "linux");
    let package = scripted(
        &fixture,
        "chmod 644 \"$HOME/.local/bin/muxroost\"\nexit 1\n",
    );
    assert_eq!(install(&package, &copy, &places), Err(Error::Restored));
    assert_eq!(mode(&copy.path), 0o755);
}

// Where `replace` moves the previous `to` while it swaps.
fn moved_aside(to: &Path) -> PathBuf {
    let name = to.file_name().unwrap().to_str().unwrap();
    to.with_file_name(format!(".{name}.{}.update-old", std::process::id()))
}

#[test]
fn a_copy_left_aside_is_put_back_rather_than_deleted() {
    let fixture = Fixture::new("aside");
    let to = fixture.dir.join("App.app");
    let old = moved_aside(&to);
    let absent = fixture.dir.join("absent");
    write(&old.join("program"), "only copy");
    assert!(replace(&absent, &to).is_err());
    assert_eq!(fs::read_to_string(to.join("program")).unwrap(), "only copy");

    // With `to` in place, a leftover is just clutter.
    write(&old.join("program"), "stale");
    assert!(replace(&absent, &to).is_err());
    assert_eq!(names(&fixture.dir), ["App.app"]);
}

#[test]
fn a_swap_that_fails_puts_the_previous_copy_back() {
    let fixture = Fixture::new("rollback");
    let to = fixture.dir.join("App.app");
    write(&to.join("program"), "previous");
    let absent = fixture.dir.join("absent");
    assert!(swap(&absent, &to, &moved_aside(&to)).is_err());
    assert_eq!(names(&fixture.dir), ["App.app"]);
    assert_eq!(names(&to), ["program"]);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_failed_backup_stops_before_installing() {
    let fixture = Fixture::new("no-backup");
    let (copy, places) = old_copy(&fixture, "linux");
    let package = fetched(&fixture, "ok").await;
    write(&places.data, "not a directory");
    assert_eq!(
        install(&package, &copy, &places),
        Err(Error::Failed(
            "Could not back up the current version".into()
        ))
    );
    assert_eq!(fs::read_to_string(&copy.path).unwrap(), OLD);
}

#[test]
fn backups_replace_and_restore_directories() {
    let fixture = Fixture::new("directories");
    let app = fixture.dir.join("a home/App.app");
    let backup = fixture.dir.join("data/previous/App.app");
    write(&app.join("Contents/program"), "old");
    write(&backup.join("stale"), "earlier");
    replace(&app, &backup).unwrap();
    assert_eq!(names(&backup), ["Contents"]);

    // A failed copy keeps the earlier backup.
    assert!(replace(&fixture.dir.join("absent"), &backup).is_err());
    assert_eq!(names(&backup), ["Contents"]);

    write(&app.join("Contents/program"), "new");
    write(&app.join("Contents/added"), "new");
    replace(&backup, &app).unwrap();
    assert_eq!(names(&app.join("Contents")), ["program"]);
    assert_eq!(
        fs::read_to_string(app.join("Contents/program")).unwrap(),
        "old"
    );
    assert_eq!(mode(&app.join("Contents/program")), 0o755);
    assert_eq!(names(app.parent().unwrap()), ["App.app"]);
    assert_eq!(names(backup.parent().unwrap()), ["App.app"]);
}

#[test]
fn a_mac_backup_is_not_named_like_an_app() {
    let fixture = Fixture::new("mac-backup");
    let (copy, places) = old_copy(&fixture, "macos");
    let backup = backup_path(&copy, &places);
    assert_eq!(backup, places.data.join("previous/MuxRoost.backup"));
}

// A second MuxRoost would otherwise turn up wherever macOS lists apps.
#[cfg(target_os = "macos")]
#[test]
fn macos_does_not_see_the_backup_as_an_app() {
    let fixture = Fixture::new("mac-backup-listed");
    let (copy, places) = old_copy(&fixture, "macos");
    let backup = backup_path(&copy, &places);
    replace(&copy.path, &backup).unwrap();
    let script = "ObjC.import('AppKit'); function run(paths) { return paths.map(
        path => $.NSWorkspace.sharedWorkspace.isFilePackageAtPath(path)).join() }";
    let output = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", script])
        .args([&copy.path, &backup])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "true,false");
}

#[test]
fn a_missing_program_or_app_is_restored() {
    for (os, script) in [
        ("linux", "rm \"$HOME/.local/bin/muxroost\"\nexit 1\n"),
        ("macos", "rm -rf \"$HOME/Applications\"\nexit 1\n"),
    ] {
        let fixture = Fixture::new(&format!("missing-{os}"));
        let (copy, places) = old_copy(&fixture, os);
        let package = scripted(&fixture, script);
        assert_eq!(install(&package, &copy, &places), Err(Error::Restored));
        assert_eq!(fs::read_to_string(copy.executable()).unwrap(), OLD, "{os}");
        assert_eq!(mode(&copy.executable()), 0o755, "{os}");
        assert_eq!(names(copy.path.parent().unwrap()).len(), 1, "{os}");
    }
}

#[test]
fn a_failed_restore_names_the_backup() {
    let fixture = Fixture::new("no-restore");
    let (copy, places) = old_copy(&fixture, "linux");
    // A file where the directory was stops the restore, even for root.
    let script = "rm -r \"$HOME/.local/bin\"\necho > \"$HOME/.local/bin\"\nexit 1\n";
    let package = scripted(&fixture, script);
    let backup = backup_path(&copy, &places);
    let error = install(&package, &copy, &places).unwrap_err();
    assert_eq!(error, Error::NotRestored(backup.clone()));
    assert_eq!(
        error.to_string(),
        format!(
            "The update failed and the previous version could not be restored. Its backup is at {}",
            backup.display()
        )
    );
    assert_eq!(fs::read_to_string(&backup).unwrap(), OLD);
}

#[test]
fn the_installer_gets_the_given_directories_and_no_input() {
    // `cat` would never finish on an open input, and the noise would fill a pipe.
    let script = "cat\nhead -c 1000000 /dev/zero\nhead -c 1000000 /dev/zero >&2\n\
                      printf %s \"${XDG_DATA_HOME-unset}\" > \"$HOME/share\"\n\
                      cp muxroost \"$HOME/.local/bin/muxroost\"\n";
    for (name, share) in [("share-set", Some("/a share")), ("share-unset", None)] {
        let fixture = Fixture::new(name);
        let (copy, places) = old_copy(&fixture, "linux");
        let places = Places {
            share: share.map(PathBuf::from),
            ..places
        };
        let package = scripted(&fixture, script);
        assert_eq!(install(&package, &copy, &places), Ok(()));
        assert_eq!(
            fs::read_to_string(places.home.join("share")).unwrap(),
            share.unwrap_or("unset")
        );
    }
}

#[test]
fn a_stuck_installer_is_stopped_with_everything_it_started() {
    let fixture = Fixture::new("stuck");
    let (copy, places) = old_copy(&fixture, "linux");
    // The subshell stands for a command that would write after the restore.
    let script = "echo half > \"$HOME/.local/bin/muxroost\"\n\
                      (sleep 2; echo late > \"$HOME/.local/bin/muxroost\") &\nwait\n";
    let package = scripted(&fixture, script);
    let started = Instant::now();
    let limit = Duration::from_millis(500);
    let result = install_within(&package, &copy, &places, limit);
    assert_eq!(result, Err(Error::Restored));
    assert!(started.elapsed() < Duration::from_secs(2));
    thread::sleep(Duration::from_millis(2500));
    assert_eq!(fs::read_to_string(&copy.path).unwrap(), OLD);
}

#[cfg(target_os = "linux")]
#[test]
fn quitting_waits_for_a_running_install() {
    let fixture = Fixture::new("quitting");
    let (copy, places) = old_copy(&fixture, "linux");
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let package = runtime.block_on(fetched(&fixture, "slow-install"));
    let path = copy.path.clone();
    let (started, running) = std::sync::mpsc::channel();
    runtime.spawn_blocking(move || {
        started.send(()).unwrap();
        install(&package, &copy, &places)
    });
    // A task that has not started yet is dropped instead.
    running.recv().unwrap();
    drop(runtime);
    assert_eq!(reported(&path), "muxroost 9.0.0\n");
}

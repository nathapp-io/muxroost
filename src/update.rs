// Version rules for in-app updates, and asking GitHub for the newest release.

pub(crate) mod install;
mod lock;
pub(crate) mod package;
mod updater;
pub(crate) mod view;

pub(crate) use updater::Phase;
pub(crate) use updater::Updater;

use std::{cell::RefCell, fmt, io::ErrorKind, path::PathBuf, process::Stdio, rc::Rc};
use tokio::process::Command;

// Deliberately not configurable: whoever picks this address picks what we install.
const RELEASES: &str = "https://github.com/nathapp-io/muxroost/releases";

// The largest release file we accept: 100 MiB.
const MAX_DOWNLOAD: u64 = 100 * 1024 * 1024;

// The command that opens the new version. The app leaves it here for `main` to run
// once the window has closed and everything the app owns has been dropped.
pub(crate) type Reopen = Rc<RefCell<Option<std::process::Command>>>;

// Field order makes the derived ordering compare major, minor, then patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version(pub u64, pub u64, pub u64);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

// Only canonical MAJOR.MINOR.PATCH. u64 parsing alone would accept "+1" and "01".
fn parse(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|part| {
        let canonical =
            part.bytes().all(|b| b.is_ascii_digit()) && (part.len() == 1 || !part.starts_with('0'));
        canonical.then(|| part.parse::<u64>().ok()).flatten()
    });
    let version = Version(parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

// Previews and other suffixed tags are never offered as updates.
pub(crate) fn release_tag(tag: &str) -> Option<Version> {
    parse(tag.strip_prefix('v')?)
}

// A preview precedes the final release with the same numbers. A version we
// cannot read is never replaced.
pub(crate) fn newer(current: &str, latest: Version) -> bool {
    let (core, preview) = match current.split_once('-') {
        Some((core, _)) => (core, true),
        None => (current, false),
    };
    parse(core).is_some_and(|core| latest > core || (preview && latest == core))
}

// Where releases come from. Only tests build one that differs from the default.
#[derive(Clone)]
pub(crate) struct Source {
    pub curl: PathBuf,
    pub releases: String,
}

impl Default for Source {
    fn default() -> Self {
        Source {
            curl: "curl".into(),
            releases: RELEASES.into(),
        }
    }
}

impl Source {
    // GitHub redirects /latest to the newest final release's tag page, so the
    // redirect target alone names the version.
    pub(crate) async fn latest(&self) -> Result<Version, String> {
        const UNREACHABLE: &str = "Could not reach GitHub";
        let output = self
            .curl(20)
            .args(["--fail", "--output", "/dev/null"])
            .args(["--write-out", "%{redirect_url}"])
            .arg(format!("{}/latest", self.releases))
            .output()
            .await
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound => "Install curl to check for updates".to_string(),
                _ => format!("Could not run curl: {error}"),
            })?;
        if !output.status.success() {
            return Err(UNREACHABLE.into());
        }
        // Anything but our own tag page, such as a captive portal, is refused.
        String::from_utf8_lossy(&output.stdout)
            .strip_prefix(&format!("{}/tag/", self.releases))
            .and_then(release_tag)
            .ok_or_else(|| "GitHub returned an unexpected release".into())
    }

    // Without a version, the page of the newest release.
    pub(crate) fn page(&self, version: Option<Version>) -> String {
        match version {
            Some(version) => format!("{}/tag/v{version}", self.releases),
            None => format!("{}/latest", self.releases),
        }
    }

    // -q must come first for curl to ignore .curlrc. Redirects stay on HTTPS.
    fn curl(&self, seconds: u32) -> Command {
        let mut command = Command::new(&self.curl);
        command
            .args(["-q", "--silent", "--show-error"])
            .args(["--proto", "=https", "--proto-redir", "=https"])
            .args(["--connect-timeout", "10", "--max-time"])
            .arg(seconds.to_string())
            .stdin(Stdio::null())
            .kill_on_drop(true);
        command
    }

    // For release files: follows GitHub to its file host, within 100 MiB.
    fn download(&self) -> Command {
        let mut command = self.curl(600);
        command.args(["--fail", "--location", "--max-filesize"]);
        command.arg(MAX_DOWNLOAD.to_string());
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const UNEXPECTED: &str = "GitHub returned an unexpected release";

    // A releases address backed by its own directory, which the fake curl reads.
    pub(super) struct Fixture {
        pub(super) dir: PathBuf,
        pub(super) source: Source,
    }

    impl Fixture {
        pub(super) fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("muxroost-update-{}-{name}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let source = Source {
                curl: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/update/curl").into(),
                releases: format!("https://fixture.invalid{}", dir.display()),
            };
            Fixture { dir, source }
        }

        async fn latest_after(&self, redirect: &str) -> Result<Version, String> {
            fs::write(self.dir.join("redirect"), redirect).unwrap();
            self.source.latest().await
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[tokio::test]
    async fn latest_reads_the_release_redirect() {
        let fixture = Fixture::new("latest");
        let tag = format!("{}/tag/v0.6.0", fixture.source.releases);
        assert_eq!(fixture.latest_after(&tag).await, Ok(Version(0, 6, 0)));
        assert_eq!(fixture.source.page(Some(Version(0, 6, 0))), tag);
        // With no version known, the newest release's page.
        let latest = format!("{}/latest", fixture.source.releases);
        assert_eq!(fixture.source.page(None), latest);
    }

    #[tokio::test]
    async fn portals_and_odd_tags_are_not_updates() {
        let fixture = Fixture::new("portals");
        let preview = format!("{}/tag/v0.6.0-preview.1", fixture.source.releases);
        // An empty redirect is a captive portal answering 200.
        for redirect in [&preview, "https://portal.invalid/login", ""] {
            assert_eq!(
                fixture.latest_after(redirect).await,
                Err(UNEXPECTED.into()),
                "{redirect}"
            );
        }
    }

    #[tokio::test]
    async fn missing_curl_and_network_errors_are_explained() {
        let fixture = Fixture::new("errors");
        let missing = Source {
            curl: "/missing/curl".into(),
            ..fixture.source.clone()
        };
        assert_eq!(
            missing.latest().await,
            Err("Install curl to check for updates".into())
        );
        // With no redirect file the fake curl exits 22.
        assert_eq!(
            fixture.source.latest().await,
            Err("Could not reach GitHub".into())
        );
    }

    fn args(command: &Command) -> Vec<&str> {
        let args = command.as_std().get_args();
        args.map(|arg| arg.to_str().unwrap()).collect()
    }

    // Dropping any of these would weaken HTTPS, .curlrc or time protections.
    const SAFETY: [&str; 10] = [
        "-q",
        "--silent",
        "--show-error",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "10",
        "--max-time",
    ];

    #[test]
    fn every_request_keeps_its_safety_arguments() {
        let source = Source::default();
        assert_eq!(args(&source.curl(20)), [&SAFETY[..], &["20"]].concat());
    }

    #[test]
    fn package_downloads_are_limited() {
        let download = ["600", "--fail", "--location", "--max-filesize", "104857600"];
        assert_eq!(
            args(&Source::default().download()),
            [&SAFETY[..], &download].concat()
        );
    }

    #[tokio::test]
    async fn downloads_are_copied_from_the_release_directory() {
        let fixture = Fixture::new("download");
        fs::create_dir(fixture.dir.join("v0.6.0")).unwrap();
        fs::write(fixture.dir.join("v0.6.0/asset"), "package").unwrap();
        let out = fixture.dir.join("out");
        let download = |name: &str| {
            let mut command = fixture.source.download();
            command.arg("--output").arg(&out).arg(format!(
                "{}/download/v0.6.0/{name}",
                fixture.source.releases
            ));
            command
        };
        assert!(download("asset").status().await.unwrap().success());
        assert_eq!(fs::read_to_string(&out).unwrap(), "package");
        let missing = download("absent").status().await.unwrap();
        assert_eq!(missing.code(), Some(22));
    }

    #[test]
    fn release_builds_use_the_official_address() {
        assert_eq!(
            Source::default().releases,
            "https://github.com/nathapp-io/muxroost/releases"
        );
    }

    #[test]
    fn only_final_release_tags_are_accepted() {
        assert_eq!(release_tag("v0.6.0"), Some(Version(0, 6, 0)));
        for bad in [
            "0.6.0",
            "v0.6",
            "v0.6.0.1",
            "v0.6.0-preview.1",
            "v0.6.0+1",
            "v+1.0.0",
            "v1..0",
            "v01.0.0",
            "v",
            "",
            "v99999999999999999999.0.0",
        ] {
            assert_eq!(release_tag(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_newer_versions_are_offered() {
        assert!(newer("0.5.1", Version(0, 5, 2)));
        assert!(newer("0.9.0", Version(0, 10, 0)));
        assert!(newer("0.6.0-preview.1", Version(0, 6, 0)));
        assert!(!newer("0.6.0", Version(0, 6, 0)));
        assert!(!newer("0.6.0", Version(0, 5, 9)));
        assert!(!newer("0.7.0-preview.1", Version(0, 6, 0)));
        assert!(!newer("unknown", Version(9, 0, 0)));
    }

    #[test]
    fn versions_print_without_the_tag_prefix() {
        assert_eq!(Version(0, 6, 0).to_string(), "0.6.0");
    }
}

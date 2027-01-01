// In-app updates: version rules, asking GitHub for the newest release, and the
// state of a check or an install.

pub(crate) mod install;
pub(crate) mod package;

use eframe::egui;
use install::Places;
use package::Installed;
use std::{
    ffi::OsString,
    fmt, fs, io,
    io::ErrorKind,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Stdio,
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};
use tokio::{process::Command, runtime::Runtime};

// Deliberately not configurable: whoever picks this address picks what we install.
const RELEASES: &str = "https://github.com/nathapp-io/muxroost/releases";

// Automatic checks: soon after startup, then daily. A failure is retried sooner.
const FIRST_CHECK: Duration = Duration::from_secs(10);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

// The largest release file we accept: 100 MiB.
const MAX_DOWNLOAD: u64 = 100 * 1024 * 1024;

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

    pub(crate) fn page(&self, version: Version) -> String {
        format!("{}/tag/v{version}", self.releases)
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

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Phase {
    Idle,
    Checking,
    Current,
    Confirm,
    Downloading,
    Installing,
    Done,
    Failed(String),
}

// What background work reports to the UI thread.
enum Message {
    Checked(Result<Version, String>),
    Installing,
    Finished(Result<(), String>),
}

// The update state shown by the app. Nothing here waits: work runs on the
// runtime and reports back through a channel.
pub(crate) struct Updater {
    pub phase: Phase,
    // Only ever a release newer than this build.
    pub latest: Option<Version>,
    pub installed: Option<Installed>,
    // Known whenever `installed` is.
    pub places: Option<Places>,
    pub source: Source,
    // The arguments this copy was launched with, to reopen it the same way.
    pub args: Vec<OsString>,
    pub started: Instant,
    // Stands in for the running executable. Only tests set it.
    exe: Option<PathBuf>,
    // When the last check finished, and whether it succeeded. Wall time,
    // because Instant can stop during sleep.
    checked: Option<(SystemTime, bool)>,
    tx: mpsc::Sender<Message>,
    rx: mpsc::Receiver<Message>,
}

impl Default for Updater {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Updater {
            phase: Phase::Idle,
            latest: None,
            installed: None,
            places: None,
            source: Source::default(),
            args: vec![],
            started: Instant::now(),
            exe: None,
            checked: None,
            tx,
            rx,
        }
    }
}

impl Updater {
    pub(crate) fn available(&self) -> bool {
        self.latest.is_some()
    }

    // Done counts too: the new version is installed and waits for a restart.
    pub(crate) fn busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Checking | Phase::Downloading | Phase::Installing | Phase::Done
        )
    }

    // How long until an automatic check, or None if none is to be scheduled.
    pub(crate) fn wait(
        &self,
        enabled: bool,
        since_start: Duration,
        now: SystemTime,
    ) -> Option<Duration> {
        // A question on screen is not replaced under the user's pointer.
        if !enabled || self.busy() || self.phase == Phase::Confirm {
            return None;
        }
        Some(match self.checked {
            None => FIRST_CHECK.saturating_sub(since_start),
            // A clock that moved backwards counts as due.
            Some((at, succeeded)) => now.duration_since(at).map_or(Duration::ZERO, |elapsed| {
                let every = if succeeded { CHECK_EVERY } else { RETRY_AFTER };
                every.saturating_sub(elapsed)
            }),
        })
    }

    pub(crate) fn due(&self, enabled: bool, since_start: Duration, now: SystemTime) -> bool {
        self.wait(enabled, since_start, now) == Some(Duration::ZERO)
    }

    pub(crate) fn check(&mut self, rt: &Runtime, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        self.phase = Phase::Checking;
        let (source, tx, ctx) = (self.source.clone(), self.tx.clone(), ctx.clone());
        rt.spawn(async move {
            let _ = tx.send(Message::Checked(source.latest().await));
            ctx.request_repaint();
        });
    }

    // Downloads the known release and installs it over this copy.
    pub(crate) fn start(&mut self, rt: &Runtime, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let (version, installed, places) = match self.target() {
            Ok(target) => target,
            Err(why) => {
                self.phase = Phase::Failed(why);
                return;
            }
        };
        self.phase = Phase::Downloading;
        let (source, tx, ctx) = (self.source.clone(), self.tx.clone(), ctx.clone());
        rt.spawn(async move {
            let installing = || {
                let _ = tx.send(Message::Installing);
                ctx.request_repaint();
            };
            let result = update(source, version, installed, places, installing).await;
            let _ = tx.send(Message::Finished(result));
            ctx.request_repaint();
        });
    }

    // What an install would replace, and with which release.
    fn target(&self) -> Result<(Version, Installed, Places), String> {
        let (Some(installed), Some(places)) = (&self.installed, &self.places) else {
            return Err("This copy was not installed with install.sh. \
                        Download the new version from the release page."
                .into());
        };
        // An unknown path resolves to nothing, so it is refused as replaced.
        let exe = self.exe.clone().map_or_else(std::env::current_exe, Ok);
        package::still_running_from(installed, &exe.unwrap_or_default())?;
        let version = self.latest.ok_or("There is no newer version to install")?;
        Ok((version, installed.clone(), places.clone()))
    }

    // Records the copy that an update may replace. Call once, at startup.
    pub(crate) fn find_installed(&mut self, exe: &Path, places: Places) {
        let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
        self.installed = package::installed(exe, &places.home, os, arch);
        self.places = Some(places);
    }

    // Takes in whatever background work has reported.
    pub(crate) fn receive(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            self.phase = match message {
                Message::Checked(result) => {
                    self.checked = Some((SystemTime::now(), result.is_ok()));
                    match result {
                        // A failure keeps what is known; a success replaces it.
                        Ok(version) => {
                            let found = newer(env!("CARGO_PKG_VERSION"), version);
                            self.latest = found.then_some(version);
                            if found {
                                Phase::Idle
                            } else {
                                Phase::Current
                            }
                        }
                        Err(why) => Phase::Failed(why),
                    }
                }
                Message::Installing => Phase::Installing,
                Message::Finished(Ok(())) => Phase::Done,
                Message::Finished(Err(why)) => Phase::Failed(why),
            };
        }
    }
}

// The directory an update is downloaded and unpacked into, removed when dropped.
struct WorkDir(PathBuf);

impl WorkDir {
    fn create(data: &Path) -> io::Result<Self> {
        fs::create_dir_all(data)?;
        let dir = data.join(format!("update-{}", std::process::id()));
        // A crashed run that had the same process ID may have left one.
        let _ = fs::remove_dir_all(&dir);
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(WorkDir(dir))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn update(
    source: Source,
    version: Version,
    installed: Installed,
    places: Places,
    installing: impl FnOnce(),
) -> Result<(), String> {
    let asset = package::asset(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or("No update is published for this system")?;
    let work =
        WorkDir::create(&places.data).map_err(|_| "Could not create a folder for the update")?;
    let package = package::fetch(&source, version, asset, &work.0).await?;
    installing();
    // Quitting drops this task but waits for the blocking thread, so that thread
    // must own the directory the installer runs in.
    tokio::task::spawn_blocking(move || {
        let result = install::install(&package, &installed, &places);
        drop(work);
        result
    })
    .await
    .map_err(|_| "The update stopped unexpectedly")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs, thread,
        time::{Duration, Instant, SystemTime},
    };
    use tokio::runtime::Runtime;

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
        assert_eq!(fixture.source.page(Version(0, 6, 0)), tag);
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

    const NEXT: Version = Version(9, 0, 0);
    const HOUR: Duration = Duration::from_secs(60 * 60);

    // Waits as the app would, one received message at a time.
    fn wait_until(updater: &mut Updater, done: impl Fn(&Updater) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done(updater) {
            assert!(Instant::now() < deadline, "stuck in {:?}", updater.phase);
            thread::sleep(Duration::from_millis(5));
            updater.receive();
        }
    }

    fn settle(updater: &mut Updater) {
        wait_until(updater, |u| {
            !matches!(
                u.phase,
                Phase::Checking | Phase::Downloading | Phase::Installing
            )
        });
    }

    fn checked(fixture: &Fixture, updater: &mut Updater, rt: &Runtime, version: &str) {
        let tag = format!("{}/tag/v{version}", fixture.source.releases);
        fs::write(fixture.dir.join("redirect"), tag).unwrap();
        updater.check(rt, &egui::Context::default());
        settle(updater);
    }

    #[test]
    fn checks_run_after_startup_and_daily() {
        let mut updater = Updater::default();
        let now = SystemTime::now();
        let seconds = Duration::from_secs;
        assert!(!updater.due(true, seconds(9), now));
        assert!(updater.due(true, seconds(10), now));
        assert!(!updater.due(false, seconds(10), now));

        updater.checked = Some((now, true));
        assert!(!updater.due(true, HOUR, now + 23 * HOUR));
        assert!(updater.due(true, HOUR, now + 24 * HOUR));
        assert!(updater.due(true, HOUR, now - seconds(1)));
        assert!(!updater.due(false, HOUR, now + 24 * HOUR));
        assert_eq!(updater.wait(true, HOUR, now + 23 * HOUR), Some(HOUR));

        // A laptop that started offline should not wait a day.
        updater.checked = Some((now, false));
        assert!(!updater.due(true, HOUR, now + HOUR - seconds(1)));
        assert!(updater.due(true, HOUR, now + HOUR));

        // A question on screen, or work under way, is never interrupted.
        for phase in [
            Phase::Confirm,
            Phase::Checking,
            Phase::Downloading,
            Phase::Installing,
            Phase::Done,
        ] {
            updater.phase = phase.clone();
            assert!(!updater.due(true, HOUR, now + 24 * HOUR), "{phase:?}");
        }
    }

    #[test]
    fn a_failed_check_keeps_a_known_update() {
        let fixture = Fixture::new("state-failed");
        let rt = Runtime::new().unwrap();
        let mut updater = Updater {
            source: fixture.source.clone(),
            ..Default::default()
        };
        checked(&fixture, &mut updater, &rt, "9.0.0");
        assert_eq!((updater.latest, &updater.phase), (Some(NEXT), &Phase::Idle));
        assert!(updater.available());
        assert!(updater.checked.is_some_and(|(_, ok)| ok));

        fs::remove_file(fixture.dir.join("redirect")).unwrap();
        updater.check(&rt, &egui::Context::default());
        assert_eq!(updater.phase, Phase::Checking);
        settle(&mut updater);
        assert_eq!(
            updater.phase,
            Phase::Failed("Could not reach GitHub".into())
        );
        assert_eq!(updater.latest, Some(NEXT));
        assert!(updater.checked.is_some_and(|(_, ok)| !ok));
    }

    #[test]
    fn the_same_version_is_not_an_update() {
        let fixture = Fixture::new("state-same");
        let rt = Runtime::new().unwrap();
        let mut updater = Updater {
            source: fixture.source.clone(),
            // A release that was withdrawn is no longer offered.
            latest: Some(NEXT),
            ..Default::default()
        };
        checked(&fixture, &mut updater, &rt, env!("CARGO_PKG_VERSION"));
        assert_eq!(updater.phase, Phase::Current);
        assert!(!updater.available());
    }

    #[test]
    fn a_second_request_while_busy_is_ignored() {
        let rt = Runtime::new().unwrap();
        let ctx = egui::Context::default();
        let mut updater = Updater::default();
        for phase in [
            Phase::Checking,
            Phase::Downloading,
            Phase::Installing,
            Phase::Done,
        ] {
            updater.phase = phase.clone();
            assert!(updater.busy());
            updater.check(&rt, &ctx);
            assert_eq!(updater.phase, phase);
            updater.start(&rt, &ctx);
            assert_eq!(updater.phase, phase);
        }
    }

    // An installed copy in a temporary home, with a newer release already found.
    fn ready(fixture: &Fixture) -> Updater {
        let root = fs::canonicalize(&fixture.dir).unwrap();
        let home = root.join("a home");
        let exe = home.join(".local/bin/muxroost");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "old").unwrap();
        Updater {
            source: fixture.source.clone(),
            latest: Some(NEXT),
            installed: package::installed(&exe, &home, "linux", "x86_64"),
            places: Some(install::Places {
                home,
                share: None,
                data: root.join("data"),
            }),
            exe: Some(exe),
            ..Default::default()
        }
    }

    #[test]
    fn an_update_needs_an_installed_copy_and_a_newer_release() {
        let fixture = Fixture::new("state-refused");
        let rt = Runtime::new().unwrap();
        let ctx = egui::Context::default();
        let refused = |updater: &mut Updater, why: &str| {
            updater.phase = Phase::Idle;
            updater.start(&rt, &ctx);
            assert_eq!(updater.phase, Phase::Failed(why.into()));
        };
        const NOT_INSTALLED: &str = "This copy was not installed with install.sh. \
                                     Download the new version from the release page.";
        refused(&mut Updater::default(), NOT_INSTALLED);

        let mut updater = ready(&fixture);
        updater.latest = None;
        refused(&mut updater, "There is no newer version to install");

        // Replaced since startup, which matters more than anything else.
        updater.exe = Some("/somewhere/else".into());
        refused(
            &mut updater,
            "MuxRoost was replaced while running. Quit and reopen it.",
        );
        assert!(!fixture.dir.join("data").exists());
    }

    // These run a fake Linux release.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    mod linux {
        use super::*;
        use std::{os::unix::fs::PermissionsExt, path::Path};

        fn release(fixture: &Fixture, kind: &str) {
            let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/update/fixture.sh");
            let built = std::process::Command::new("sh")
                .arg(script)
                .arg(&fixture.dir)
                .args([&NEXT.to_string(), kind])
                .status()
                .unwrap();
            assert!(built.success(), "{kind}");
        }

        fn work_dirs(data: &Path) -> usize {
            fs::read_dir(data).map_or(0, |entries| {
                entries
                    .filter(|e| {
                        let name = e.as_ref().unwrap().file_name();
                        name.to_string_lossy().starts_with("update-")
                    })
                    .count()
            })
        }

        // Read with `sh`, since running a file another thread may hold open can fail.
        fn reported(path: &Path) -> String {
            let output = std::process::Command::new("sh").arg(path).output().unwrap();
            String::from_utf8(output.stdout).unwrap()
        }

        #[test]
        fn an_update_runs_from_download_to_done() {
            let fixture = Fixture::new("state-good");
            release(&fixture, "good");
            let rt = Runtime::new().unwrap();
            let mut updater = ready(&fixture);
            updater.start(&rt, &egui::Context::default());
            assert_eq!(updater.phase, Phase::Downloading);
            settle(&mut updater);
            assert_eq!(updater.phase, Phase::Done);
            assert_eq!(reported(updater.exe.as_ref().unwrap()), "muxroost 9.0.0\n");
            assert_eq!(work_dirs(&fixture.dir.join("data")), 0);
        }

        #[test]
        fn a_failed_update_removes_its_working_directory() {
            for (kind, why) in [
                ("checksum", "The download does not match its checksum"),
                (
                    "early-exit",
                    "The update could not be installed. Your current version is unchanged.",
                ),
            ] {
                let fixture = Fixture::new(&format!("state-{kind}"));
                release(&fixture, kind);
                let rt = Runtime::new().unwrap();
                let mut updater = ready(&fixture);
                updater.start(&rt, &egui::Context::default());
                settle(&mut updater);
                assert_eq!(updater.phase, Phase::Failed(why.into()), "{kind}");
                assert_eq!(work_dirs(&fixture.dir.join("data")), 0, "{kind}");
            }
        }

        #[test]
        fn quitting_during_an_install_keeps_the_package_until_it_finishes() {
            let fixture = Fixture::new("state-quit-install");
            release(&fixture, "slow-install");
            let rt = Runtime::new().unwrap();
            let mut updater = ready(&fixture);
            let (installed, places) = (updater.installed.clone(), updater.places.clone());
            let backup = install::backup_path(&installed.unwrap(), &places.unwrap());
            updater.start(&rt, &egui::Context::default());
            // The backup is the installer's first step, so its thread is running.
            wait_until(&mut updater, |_| backup.exists());
            drop(rt);
            assert_eq!(reported(updater.exe.as_ref().unwrap()), "muxroost 9.0.0\n");
            assert_eq!(work_dirs(&fixture.dir.join("data")), 0);
        }

        #[test]
        fn quitting_during_a_download_removes_the_working_directory() {
            let fixture = Fixture::new("state-quit-download");
            release(&fixture, "good");
            fs::write(fixture.dir.join("stall"), "").unwrap();
            let stalled = fixture.dir.join("stalled");
            let rt = Runtime::new().unwrap();
            let mut updater = ready(&fixture);
            updater.start(&rt, &egui::Context::default());
            wait_until(&mut updater, |_| stalled.exists());

            let data = fixture.dir.join("data");
            let work = data.join(format!("update-{}", std::process::id()));
            let mode = fs::metadata(work).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
            drop(rt);
            assert_eq!(work_dirs(&data), 0);
            let exe = updater.exe.as_ref().unwrap();
            assert_eq!(fs::read_to_string(exe).unwrap(), "old");
        }
    }
}

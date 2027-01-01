// The state of a check or an install, and the schedule of automatic checks.

use super::{
    install::{self, Places},
    newer,
    package::{self, Installed},
    Source, Version,
};
use eframe::egui;
use std::{
    ffi::OsString,
    fs, io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};
use tokio::runtime::Runtime;

// Automatic checks: soon after startup, then daily. A failure is retried sooner.
const FIRST_CHECK: Duration = Duration::from_secs(10);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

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
    use crate::update::tests::Fixture;
    use std::{fs, thread};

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

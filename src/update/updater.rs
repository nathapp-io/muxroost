// The state of a check or an install, and the schedule of automatic checks.

use super::{
    install::{self, Places},
    newer,
    package::{self, Installed},
    Reopen, Source, Version,
};
use eframe::egui;
use std::{
    ffi::OsString,
    fs,
    future::Future,
    io,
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

const STOPPED: &str = "The update stopped unexpectedly";
pub(crate) const NOT_INSTALLED: &str =
    "This copy was not installed with install.sh. Download the new version from the release page.";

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
    // Filled once an install is done, and shared with `main`.
    pub reopen: Reopen,
    pub started: Instant,
    // Stands in for the running executable. Only tests set it.
    exe: Option<PathBuf>,
    // When the last check finished, and whether it succeeded. Wall time,
    // because Instant can stop during sleep.
    checked: Option<(SystemTime, bool)>,
    // The last failure was an install's. An automatic check must not replace
    // it: it may be the only mention of where the backup is.
    install_failed: bool,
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
            reopen: Default::default(),
            started: Instant::now(),
            exe: None,
            checked: None,
            install_failed: false,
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
        // Neither a question on screen nor an install error is replaced unasked.
        let unread = self.install_failed && matches!(self.phase, Phase::Failed(_));
        if !enabled || self.busy() || self.phase == Phase::Confirm || unread {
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
        self.install_failed = false;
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
                self.install_failed = true;
                self.phase = Phase::Failed(why);
                return;
            }
        };
        let (tx, repaint) = (self.tx.clone(), ctx.clone());
        let installing = move || {
            let _ = tx.send(Message::Installing);
            repaint.request_repaint();
        };
        let source = self.source.clone();
        let install = update(source, version, installed, places, installing);
        self.run_install(rt, ctx, install);
    }

    // Runs an install in its own task, so that even a panic in it is reported
    // rather than leaving the updater busy for good.
    fn run_install(
        &mut self,
        rt: &Runtime,
        ctx: &egui::Context,
        install: impl Future<Output = Result<(), String>> + Send + 'static,
    ) {
        self.install_failed = false;
        self.phase = Phase::Downloading;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let install = rt.spawn(install);
        rt.spawn(async move {
            let result = install.await.unwrap_or_else(|_| Err(STOPPED.into()));
            let _ = tx.send(Message::Finished(result));
            ctx.request_repaint();
        });
    }

    // What an install would replace, and with which release.
    fn target(&self) -> Result<(Version, Installed, Places), String> {
        let (Some(installed), Some(places)) = (&self.installed, &self.places) else {
            return Err(NOT_INSTALLED.into());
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

    // True once, when an install is done and the window should close for the new version.
    pub(crate) fn schedule_restart(&mut self) -> bool {
        if self.phase != Phase::Done || self.reopen.borrow().is_some() {
            return false;
        }
        let Some(installed) = &self.installed else {
            return false;
        };
        let command = install::restart(installed, &self.args);
        *self.reopen.borrow_mut() = Some(command);
        true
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
                Message::Finished(Err(why)) => {
                    self.install_failed = true;
                    Phase::Failed(why)
                }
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
    .map_err(|_| STOPPED)?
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
        // Unlike a failed install, this does not stop the hourly retry.
        assert!(updater.due(true, HOUR, SystemTime::now() + HOUR));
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
        // Nothing here may reach the network if the guard ever breaks.
        updater.source.curl = "/missing/curl".into();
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

    #[test]
    fn a_refused_install_stays_until_the_user_acts() {
        let rt = Runtime::new().unwrap();
        let mut updater = Updater::default();
        updater.source.curl = "/missing/curl".into();
        let tomorrow = SystemTime::now() + 25 * HOUR;
        updater.start(&rt, &egui::Context::default());
        assert!(matches!(updater.phase, Phase::Failed(_)));
        assert!(!updater.due(true, HOUR, tomorrow));
        assert_eq!(updater.wait(true, HOUR, tomorrow), None);

        // Moving on from the message resumes the schedule.
        updater.phase = Phase::Idle;
        assert!(updater.due(true, HOUR, tomorrow));
    }

    #[test]
    fn a_download_that_panics_is_reported() {
        let rt = Runtime::new().unwrap();
        let mut updater = Updater::default();
        updater.run_install(&rt, &egui::Context::default(), async {
            panic!("a panic this test expects")
        });
        assert_eq!(updater.phase, Phase::Downloading);
        settle(&mut updater);
        let stopped = Phase::Failed("The update stopped unexpectedly".into());
        assert_eq!(updater.phase, stopped);
    }

    // The repaint clock can stop during sleep, so a day is never waited in one go.
    #[test]
    fn the_app_wakes_at_least_hourly_for_a_check() {
        let mut app = crate::App::empty(Default::default(), vec![], String::new());
        app.updates.checked = Some((SystemTime::now(), true));
        let ctx = egui::Context::default();
        let (delays, requested) = std::sync::mpsc::channel();
        ctx.set_request_repaint_callback(move |info| delays.send(info.delay).unwrap());
        app.update_tick(&ctx);
        let delay = requested.try_recv().unwrap();
        // egui takes one predicted frame off the request.
        assert!(
            delay <= HOUR && delay > HOUR - Duration::from_secs(1),
            "{delay:?}"
        );
    }

    #[test]
    fn a_finished_update_closes_the_window_once() {
        use egui::{ViewportCommand, ViewportId};
        let fixture = Fixture::new("state-restart");
        let mut app = crate::App::empty(Default::default(), vec![], String::new());
        app.prefs.check_updates = false;
        app.updates = ready(&fixture);
        app.updates.args = vec!["/work/hosts.toml".into()];
        let reopen = app.updates.reopen.clone();
        let ctx = egui::Context::default();
        let closes = |app: &mut crate::App| {
            let output = ctx.run(Default::default(), |ctx| app.update_tick(ctx));
            let commands = &output.viewport_output[&ViewportId::ROOT].commands;
            let close = |command: &&ViewportCommand| **command == ViewportCommand::Close;
            commands.iter().filter(close).count()
        };
        assert_eq!(closes(&mut app), 0);

        // Without knowing what was installed there is nothing to reopen.
        app.updates.phase = Phase::Done;
        let installed = app.updates.installed.take();
        assert_eq!(closes(&mut app), 0);
        assert!(reopen.borrow().is_none());

        app.updates.installed = installed;
        assert_eq!(closes(&mut app), 1);
        assert_eq!(closes(&mut app), 0);
        let command = reopen.take().unwrap();
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["/work/hosts.toml"]);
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
        fn an_install_error_outlasts_an_overdue_check() {
            let fixture = Fixture::new("state-unread");
            release(&fixture, "early-exit");
            let mut app = crate::App::empty(Default::default(), vec![], String::new());
            app.updates = ready(&fixture);
            let ctx = egui::Context::default();
            app.updates.start(&app.runtime, &ctx);
            // Falls due while the install runs.
            app.updates.checked = Some((SystemTime::now() - 25 * HOUR, true));

            let deadline = Instant::now() + Duration::from_secs(20);
            while matches!(app.updates.phase, Phase::Downloading | Phase::Installing) {
                assert!(Instant::now() < deadline, "stuck");
                thread::sleep(Duration::from_millis(5));
                app.update_tick(&ctx);
            }
            let why = "The update could not be installed. Your current version is unchanged.";
            app.update_tick(&ctx);
            assert_eq!(app.updates.phase, Phase::Failed(why.into()));

            app.updates.check(&app.runtime, &ctx);
            assert_eq!(app.updates.phase, Phase::Checking);
            settle(&mut app.updates);
            assert_eq!(app.updates.phase, Phase::Idle);
            let tomorrow = SystemTime::now() + 25 * HOUR;
            assert!(app.updates.due(true, HOUR, tomorrow));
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

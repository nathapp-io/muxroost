// The state of a check or an install, and the schedule of automatic checks.

use super::{
    install::{self, Error, Places},
    lock, newer,
    package::{self, Installed, Package},
    Reopen, Source, Version,
};
use crate::alerts;
use eframe::egui;
use std::{
    ffi::OsString,
    fs,
    future::Future,
    io::{self, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{mpsc, Arc},
    time::{Duration, Instant, SystemTime},
};
use tokio::runtime::Runtime;

// Automatic checks: soon after startup, then daily. A failure is retried sooner.
const FIRST_CHECK: Duration = Duration::from_secs(10);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

const STOPPED: &str = "The update stopped unexpectedly";
const NOT_INSTALLED: &str =
    "This copy was not installed with install.sh. Download the new version from the release page.";
const NOT_PUBLISHED: &str = "No update is published for this system. See the release page.";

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
    RestoredRestartRequired,
    // Failed with no way to retry. Stays for the rest of the session.
    Stuck(String),
}

// What background work reports to the UI thread.
enum Message {
    Checked(Result<Version, String>),
    Installing,
    Finished(Result<(), Error>),
}

// Sends a desktop notification.
type Announce = Arc<dyn Fn(Command) + Send + Sync>;

// The update state shown by the app. Nothing here waits: work runs on the
// runtime and reports back through a channel.
pub(crate) struct Updater {
    pub phase: Phase,
    // Only ever a release newer than this build.
    pub latest: Option<Version>,
    pub installed: Option<Installed>,
    // Tests replace it. Under test the default sends nothing.
    pub announce: Announce,
    // Whether releases include a package for this system.
    pub published: bool,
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
            published: package::asset(std::env::consts::OS, std::env::consts::ARCH).is_some(),
            places: None,
            announce: Arc::new(|notification| {
                if !cfg!(test) {
                    install::succeeds_within(notification, crate::NOTIFY_LIMIT);
                }
            }),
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

    // Why a copy with nothing recorded as installed cannot update itself.
    pub(crate) fn not_installable(&self) -> &'static str {
        if self.published {
            NOT_INSTALLED
        } else {
            NOT_PUBLISHED
        }
    }

    // Done counts too: the new version is installed and waits for a restart.
    // So does Stuck: nothing may follow it.
    pub(crate) fn busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Checking
                | Phase::Downloading
                | Phase::Installing
                | Phase::Done
                | Phase::RestoredRestartRequired
                | Phase::Stuck(_)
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
        let (source, exe) = (self.source.clone(), self.exe.clone());
        let announce = self.announce.clone();
        let install = update(
            source, version, installed, places, exe, announce, installing,
        );
        self.run_install(rt, ctx, install);
    }

    // Runs an install in its own task, so that even a panic in it is reported
    // rather than leaving the updater busy for good.
    fn run_install(
        &mut self,
        rt: &Runtime,
        ctx: &egui::Context,
        install: impl Future<Output = Result<(), Error>> + Send + 'static,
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
            return Err(self.not_installable().into());
        };
        running(installed, self.exe.clone())?;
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
                Message::Finished(Err(error @ Error::NotRestored(_))) => {
                    Phase::Stuck(error.to_string())
                }
                Message::Finished(Err(Error::Restored)) => Phase::RestoredRestartRequired,
                Message::Finished(Err(Error::Failed(why))) => {
                    self.install_failed = true;
                    Phase::Failed(why)
                }
            };
        }
    }
}

// Refuses a copy that is no longer the one this process started from.
// `exe` stands in for the running executable in tests.
fn running(installed: &Installed, exe: Option<PathBuf>) -> Result<(), String> {
    // An unknown path resolves to nothing, so it is refused as replaced.
    let exe = exe.map_or_else(std::env::current_exe, Ok);
    package::still_running_from(installed, &exe.unwrap_or_default())
}

// The download can take minutes, so the copy is checked again, and under a lock
// that other windows respect, before anything is touched.
fn install_alone(
    package: &Package,
    installed: &Installed,
    places: &Places,
    exe: Option<PathBuf>,
) -> Result<(), Error> {
    // Held until the install, and any restore, is over.
    let _lock = lock::acquire(&places.data)
        .map_err(|_| "Could not lock the update folder")?
        .ok_or("Another copy of MuxRoost is installing an update.")?;
    running(installed, exe)?;
    install::install(package, installed, places)
}

// Said from the install's own thread, which outlives the window.
fn warn(announce: &Announce, message: &str) {
    // Not eprintln!, which panics if nothing is reading.
    let _ = writeln!(io::stderr(), "MuxRoost: {message}");
    announce(alerts::update_notification(
        cfg!(target_os = "macos"),
        message,
    ));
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
    exe: Option<PathBuf>,
    announce: Announce,
    installing: impl FnOnce(),
) -> Result<(), Error> {
    let asset = package::asset(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or("No update is published for this system")?;
    let work =
        WorkDir::create(&places.data).map_err(|_| "Could not create a folder for the update")?;
    let package = package::fetch(&source, version, asset, &work.0).await?;
    installing();
    // Quitting drops this task but waits for the blocking thread, so that thread
    // must own the directory the installer runs in.
    tokio::task::spawn_blocking(move || {
        let result = install_alone(&package, &installed, &places, exe);
        drop(work);
        if let Err(error @ Error::NotRestored(_)) = &result {
            warn(&announce, &error.to_string());
        }
        result
    })
    .await
    .map_err(|_| STOPPED)?
}

#[cfg(test)]
mod tests;

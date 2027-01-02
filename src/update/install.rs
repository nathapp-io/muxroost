// Backing up the installed copy, running the package's installer and undoing a failure,
// then reopening the new version. Whatever fails here, a version that works must stay
// installed.

use super::package::{executable_in, Installed, Package};
use std::{
    ffi::OsString,
    fs, io,
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

// How long install.sh may take before it counts as failed.
const INSTALL_LIMIT: Duration = Duration::from_secs(120);

// How long a restart waits for this version's children to finish.
const REAP_LIMIT: Duration = Duration::from_secs(2);

// The directories an update reads and writes.
#[derive(Clone)]
pub(crate) struct Places {
    pub home: PathBuf,
    // XDG_DATA_HOME, when it is set.
    pub share: Option<PathBuf>,
    // The app's own storage, which holds the backup.
    pub data: PathBuf,
}

// The new version starts in whatever directory this one ends in.
pub(crate) fn absolute_args(args: impl Iterator<Item = OsString>, cwd: &Path) -> Vec<OsString> {
    // Joining an absolute path gives that path.
    args.map(|arg| cwd.join(arg).into_os_string()).collect()
}

// The command that opens the installed copy the way this one was opened.
pub(crate) fn restart(installed: &Installed, args: &[OsString]) -> Command {
    if !installed.app {
        let mut command = Command::new(&installed.path);
        command.args(args);
        return command;
    }
    // Without -n, `open` would only focus a copy that is still closing.
    let mut command = Command::new("open");
    command.arg("-n").arg(&installed.path);
    if !args.is_empty() {
        command.arg("--args").args(args);
    }
    command
}

// Starts what `restart` built. On Linux this returns only on failure.
pub(crate) fn launch(mut command: Command) -> io::Result<()> {
    if !cfg!(target_os = "macos") {
        reap_children();
        return Err(command.exec());
    }
    // `open` exits once the app is on its way, and reports if it is not.
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("open failed with {status}")))
    }
}

// `exec` keeps the process, so a child not collected first stays defunct under the
// new version. The Tokio runtime is gone by now, so nothing else is waiting on
// children, except a closing terminal's thread, which ignores losing its client.
// A child that lives on, such as a browser opener, does not hold up the restart.
fn reap_children() {
    let started = Instant::now();
    while started.elapsed() < REAP_LIMIT {
        // SAFETY: a null status pointer is allowed, and WNOHANG never blocks.
        match unsafe { libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) } {
            // Children are left, and all of them are still running.
            0 => thread::sleep(Duration::from_millis(20)),
            // None are left.
            -1 => return,
            _ => {}
        }
    }
}

// Why an install failed.
#[derive(Debug, PartialEq)]
pub(crate) enum Error {
    // A working copy is installed, so it is worth trying again.
    Failed(String),
    // The restored executable has a different identity from the running one.
    Restored,
    // It may not be, and the backup at this path is the way back. Trying again
    // could replace that backup with a broken copy.
    NotRestored(PathBuf),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Failed(why) => f.write_str(why),
            Error::Restored => f.write_str(
                "Your previous version was restored. Quit and reopen MuxRoost before trying again.",
            ),
            Error::NotRestored(backup) => write!(
                f,
                "The update failed and the previous version could not be restored. \
                 Its backup is at {}",
                backup.display()
            ),
        }
    }
}

impl From<&str> for Error {
    fn from(why: &str) -> Self {
        Error::Failed(why.into())
    }
}

impl From<String> for Error {
    fn from(why: String) -> Self {
        Error::Failed(why)
    }
}

// Blocks until done, so call it on a blocking thread.
pub(crate) fn install(
    package: &Package,
    installed: &Installed,
    places: &Places,
) -> Result<(), Error> {
    install_within(package, installed, places, INSTALL_LIMIT)
}

pub(crate) fn backup_path(installed: &Installed, places: &Places) -> PathBuf {
    let name = if installed.app {
        // macOS lists anything ending in .app, so the backup would be a second MuxRoost.
        "MuxRoost.backup"
    } else {
        "muxroost"
    };
    places.data.join("previous").join(name)
}

fn install_within(
    package: &Package,
    installed: &Installed,
    places: &Places,
    limit: Duration,
) -> Result<(), Error> {
    let backup = backup_path(installed, places);
    replace(&installed.path, &backup).map_err(|_| "Could not back up the current version")?;
    // An installer can report success and still leave the wrong program behind.
    if run_installer(package, places, limit) && matches_package(installed, package) {
        return Ok(());
    }
    // Restoring an intact copy could fail on a full disk, and would block a retry.
    let unchanged = "The update could not be installed. Your current version is unchanged.";
    if untouched(installed, &backup) {
        return Err(unchanged.into());
    }
    Err(match replace(&backup, &installed.path) {
        Ok(()) => Error::Restored,
        Err(_) if untouched(installed, &backup) => unchanged.into(),
        Err(_) => Error::NotRestored(backup),
    })
}

// Runs install.sh and reports whether it succeeded in time.
fn run_installer(package: &Package, places: &Places, limit: Duration) -> bool {
    let mut command = Command::new("sh");
    command
        .arg("install.sh")
        .current_dir(&package.dir)
        .env("HOME", &places.home);
    match &places.share {
        Some(share) => command.env("XDG_DATA_HOME", share),
        None => command.env_remove("XDG_DATA_HOME"),
    };
    succeeds_within(command, limit)
}

// Runs a tool and reports whether it succeeded in time. One that is still running
// at the limit is killed and reaped.
pub(crate) fn succeeds_within(mut command: Command, limit: Duration) -> bool {
    command
        // Nothing reads the output, and a full pipe would stall the tool.
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Its own group, so that everything it starts can be stopped with it.
        .process_group(0);
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if started.elapsed() < limit => thread::sleep(Duration::from_millis(50)),
            _ => break,
        }
    }
    // The whole group, so nothing keeps running, or writing, after this returns.
    // SAFETY: the child is not yet reaped, so its group ID cannot belong to anyone else.
    unsafe { libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL) };
    let _ = child.wait();
    false
}

fn matches_package(installed: &Installed, package: &Package) -> bool {
    let name = if installed.app {
        "MuxRoost.app"
    } else {
        "muxroost"
    };
    let packaged = executable_in(&package.dir.join(name), installed.app);
    let same = matches!(
        (fs::read(installed.executable()), fs::read(packaged)),
        (Ok(installed), Ok(packaged)) if installed == packaged
    );
    same && (!installed.app || signed(&installed.path))
}

// Whether the installed copy is still the one that was backed up.
fn untouched(installed: &Installed, backup: &Path) -> bool {
    // The mode includes the file type, so a link put in its place does not match.
    let read = |path: PathBuf| {
        let mode = fs::symlink_metadata(&path).ok()?.mode();
        Some((mode, fs::read(path).ok()?))
    };
    let now = read(installed.executable());
    now.is_some()
        && now == read(executable_in(backup, installed.app))
        && (!installed.app || signed(&installed.path))
}

// Only macOS apps are signed.
fn signed(app: &Path) -> bool {
    let mut codesign = Command::new("codesign");
    codesign.args(["--verify", "--strict"]).arg(app);
    succeeds(codesign)
}

// Runs a tool without letting it read or write the app's terminal.
fn succeeds(mut command: Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

// Puts a copy of `from` at `to`, which may be missing. The copy is made beside `to`
// and renamed into place, so a failure leaves what was there.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    fs::create_dir_all(parent)?;
    // The process ID keeps two running copies from sharing a half-made file.
    let beside = |suffix: &str| {
        let name = name.to_string_lossy();
        parent.join(format!(".{name}.{}.{suffix}", std::process::id()))
    };
    let (new, old) = (beside("update-new"), beside("update-old"));
    // A leftover would be merged into the new copy.
    remove(&new);
    // An interrupted run can leave `old` as the only copy of `to`.
    if fs::symlink_metadata(to).is_ok() {
        remove(&old);
    } else {
        let _ = fs::rename(&old, to);
    }
    let result = copy(from, &new).and_then(|()| swap(&new, to, &old));
    remove(&new);
    result
}

fn swap(new: &Path, to: &Path, old: &Path) -> io::Result<()> {
    // One step for a file. A directory with contents has to be moved aside first.
    if fs::rename(new, to).is_ok() {
        return Ok(());
    }
    fs::rename(to, old)?;
    // If putting it back fails too, `old` is all that is left, so it stays.
    fs::rename(new, to).inspect_err(|_| {
        let _ = fs::rename(old, to);
    })?;
    remove(old);
    Ok(())
}

// ditto keeps an app's signature intact. Elsewhere only tests copy directories.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("ditto")
    } else if from.is_dir() {
        let mut cp = Command::new("cp");
        cp.args(["-R", "-p"]);
        cp
    } else {
        return fs::copy(from, to).map(drop);
    };
    command.arg(from).arg(to);
    succeeds(command)
        .then_some(())
        .ok_or_else(|| io::Error::other("copy failed"))
}

// Removes a file or a directory, if there is one.
fn remove(path: &Path) {
    if fs::remove_dir_all(path).is_err() {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests;

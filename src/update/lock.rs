// Lets one copy of MuxRoost at a time install an update.

use std::{fs, io, os::fd::AsRawFd, path::Path};

// Held while it lives. The kernel releases it if the process dies.
pub(super) struct Lock(fs::File);

// None if someone else holds it. Never waits.
pub(super) fn acquire(data: &Path) -> io::Result<Option<Lock>> {
    fs::create_dir_all(data)?;
    // std opens files close-on-exec, so the installer is not handed the lock.
    let file = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data.join("update.lock"))?;
    // SAFETY: the descriptor is open for as long as `file` lives.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(Lock(file)));
    }
    let error = io::Error::last_os_error();
    match error.kind() {
        io::ErrorKind::WouldBlock => Ok(None),
        _ => Err(error),
    }
}

impl Drop for Lock {
    // Closing would do, except that a child another thread is starting briefly
    // shares the open file, and with it the lock.
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::tests::Fixture;

    #[test]
    fn only_one_holder_at_a_time() {
        let fixture = Fixture::new("lock");
        let data = fixture.dir.join("not made yet");
        let first = acquire(&data).unwrap();
        assert!(first.is_some());
        assert!(acquire(&data).unwrap().is_none());
        drop(first);
        assert!(acquire(&data).unwrap().is_some());
    }
}

// A single worker owns the child and multiplexes both directions. The UI
// keeps only a resize handle and a wake pipe, released even for hidden tabs.
use super::*;
use std::os::fd::{AsRawFd, BorrowedFd, RawFd};

pub(super) struct Control {
    pub(super) master: Box<dyn MasterPty + Send>,
    wake: std::io::PipeWriter,
}
pub(super) type Handle = Arc<Mutex<Option<Control>>>;

pub(super) fn wake(handle: &Handle) {
    if let Some(control) = handle.lock().unwrap().as_mut() {
        // A full nonblocking pipe already signals pending work.
        let _ = control.wake.write(&[1]);
    }
}

fn nonblocking(fd: RawFd) -> std::io::Result<()> {
    // SAFETY: caller owns the open descriptor throughout these calls.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

pub(super) struct Worker {
    file: std::fs::File,
    pipe: std::io::PipeReader,
    control: Handle,
    rx: mpsc::Receiver<Vec<u8>>,
}

impl Worker {
    pub(super) fn new(
        master: Box<dyn MasterPty + Send>,
        rx: mpsc::Receiver<Vec<u8>>,
    ) -> Option<(Self, Handle)> {
        // SAFETY: master stays alive while its descriptor is duplicated.
        let fd = unsafe { BorrowedFd::borrow_raw(master.as_raw_fd()?) };
        let file = std::fs::File::from(fd.try_clone_to_owned().ok()?);
        let (pipe, wake) = std::io::pipe().ok()?;
        nonblocking(file.as_raw_fd()).ok()?;
        nonblocking(wake.as_raw_fd()).ok()?;
        let control = Arc::new(Mutex::new(Some(Control { master, wake })));
        Some((
            Self {
                file,
                pipe,
                control: control.clone(),
                rx,
            },
            control,
        ))
    }

    pub(super) fn run(
        mut self,
        mut child: Box<dyn portable_pty::Child + Send + Sync>,
        stopped: Arc<AtomicBool>,
        repaint: Arc<AtomicBool>,
        screen: Arc<Mutex<osc::Parser>>,
        ctx: egui::Context,
    ) {
        use std::io::ErrorKind::{Interrupted, WouldBlock};
        let mut buf = [0; 8192];
        let mut bytes = Vec::new();
        let mut offset = 0;
        let mut fds = [
            libc::pollfd {
                fd: self.file.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: self.pipe.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // A descendant can inherit the slave and keep it continuously
        // readable after the direct client has exited.
        let mut last_check = std::time::Instant::now();
        while !stopped.load(Ordering::Acquire) {
            if offset == bytes.len() {
                if let Ok(next) = self.rx.try_recv() {
                    bytes = next;
                    offset = 0;
                }
            }
            fds[0].events = libc::POLLIN
                | if offset < bytes.len() {
                    libc::POLLOUT
                } else {
                    0
                };
            // SAFETY: both descriptors stay open and the array has two elements.
            let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, 500) };
            if ready < 0 {
                if std::io::Error::last_os_error().kind() == Interrupted {
                    continue;
                }
                break;
            }
            if fds[1].revents != 0 {
                let _ = self.pipe.read(&mut buf);
            }
            if stopped.load(Ordering::Acquire) {
                break;
            }
            if fds[0].revents & libc::POLLIN != 0 {
                match self.file.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if !update_screen(&screen, |parser| parser.process(&buf[..n])) {
                            break;
                        }
                        if repaint.swap(false, Ordering::AcqRel) {
                            ctx.request_repaint_after(std::time::Duration::from_millis(1));
                        }
                    }
                    Err(e) if matches!(e.kind(), Interrupted | WouldBlock) => (),
                    Err(_) => break,
                }
            } else if fds[0].revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
                break;
            }
            if ready == 0 || last_check.elapsed() >= std::time::Duration::from_millis(500) {
                if !matches!(child.try_wait(), Ok(None)) {
                    break;
                }
                last_check = std::time::Instant::now();
            }
            if fds[0].revents & libc::POLLOUT != 0 && !stopped.load(Ordering::Acquire) {
                match self.file.write(&bytes[offset..]) {
                    Ok(0) => break,
                    Ok(n) => offset += n,
                    Err(e) if matches!(e.kind(), Interrupted | WouldBlock) => (),
                    Err(_) => break,
                }
            }
        }
        stopped.store(true, Ordering::Release);
        self.control.lock().unwrap().take();
        drop(self);
        ctx.request_repaint();
        if matches!(child.try_wait(), Ok(None)) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

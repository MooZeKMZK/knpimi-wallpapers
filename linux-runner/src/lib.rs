pub mod config;
pub mod fps;
pub mod gl_renderer;
pub mod headless;
pub mod pid;
pub mod power;
pub mod preview;
pub mod wayland;
pub mod x11;

pub(crate) mod signals {
    use signal_hook_registry::SigId;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    /// Async-signal-safe watcher for `SIGHUP` (reload), `SIGINT`, and `SIGTERM` (quit)
    /// backed by a non-blocking self-pipe so `poll()` wakes immediately with zero busy-spinning.
    pub(crate) struct SignalWatcher {
        read_fd: i32,
        write_fd: i32,
        quit: Arc<AtomicBool>,
        reload: Arc<AtomicBool>,
        ids: Vec<SigId>,
    }

    impl SignalWatcher {
        pub(crate) fn install() -> Result<Self, String> {
            let mut fds = [0i32; 2];
            let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) };
            if rc != 0 {
                return Err(format!(
                    "pipe2 failed for signal watcher: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let read_fd = fds[0];
            let write_fd = fds[1];
            let quit = Arc::new(AtomicBool::new(false));
            let reload = Arc::new(AtomicBool::new(false));
            let mut ids = Vec::with_capacity(3);

            let register_flag = |sig: i32,
                                 flag: Arc<AtomicBool>,
                                 byte: u8,
                                 ids: &mut Vec<SigId>|
             -> Result<(), String> {
                let id = unsafe {
                    signal_hook_registry::register(sig, move || {
                        flag.store(true, Ordering::Release);
                        let buf = [byte];
                        let _ = libc::write(write_fd, buf.as_ptr().cast(), 1);
                    })
                }
                .map_err(|e| format!("failed to register signal {sig}: {e}"))?;
                ids.push(id);
                Ok(())
            };

            if let Err(err) = register_flag(libc::SIGHUP, Arc::clone(&reload), b'R', &mut ids)
                .and_then(|_| register_flag(libc::SIGINT, Arc::clone(&quit), b'Q', &mut ids))
                .and_then(|_| register_flag(libc::SIGTERM, Arc::clone(&quit), b'Q', &mut ids))
            {
                for id in ids {
                    signal_hook_registry::unregister(id);
                }
                unsafe {
                    libc::close(read_fd);
                    libc::close(write_fd);
                }
                return Err(err);
            }

            Ok(Self {
                read_fd,
                write_fd,
                quit,
                reload,
                ids,
            })
        }

        pub(crate) fn read_fd(&self) -> i32 {
            self.read_fd
        }

        pub(crate) fn drain(&self) {
            let mut buf = [0u8; 64];
            loop {
                let n = unsafe { libc::read(self.read_fd, buf.as_mut_ptr().cast(), buf.len()) };
                if n <= 0 {
                    break;
                }
            }
        }

        pub(crate) fn should_quit(&self) -> bool {
            self.quit.load(Ordering::Acquire)
        }

        pub(crate) fn take_reload(&self) -> bool {
            self.reload.swap(false, Ordering::AcqRel)
        }
    }

    impl Drop for SignalWatcher {
        fn drop(&mut self) {
            // Unregister handlers before closing pipe fds so no handler writes to a closed fd.
            for id in self.ids.drain(..) {
                signal_hook_registry::unregister(id);
            }
            unsafe {
                libc::close(self.read_fd);
                libc::close(self.write_fd);
            }
        }
    }
}

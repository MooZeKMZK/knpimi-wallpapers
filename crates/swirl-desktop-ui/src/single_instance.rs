fn sanitize_lock_name(lock_name: &str) -> Result<String, String> {
    let trimmed = lock_name.trim();
    if trimmed.is_empty() {
        return Err("lock name must not be empty".to_string());
    }
    let sanitized: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if sanitized == "." || sanitized == ".." {
        return Err(format!("invalid lock name: `{lock_name}`"));
    }
    Ok(sanitized)
}

#[cfg(unix)]
mod imp {
    use super::sanitize_lock_name;
    use std::ffi::OsStr;
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    use std::path::PathBuf;

    pub fn lock_file_path_for(
        lock_name: &str,
        xdg_runtime_dir: Option<&OsStr>,
        uid: u32,
    ) -> Result<PathBuf, String> {
        let sanitized = sanitize_lock_name(lock_name)?;
        if let Some(dir) = xdg_runtime_dir.filter(|v| !v.is_empty()) {
            Ok(PathBuf::from(dir).join(format!("{sanitized}.lock")))
        } else {
            Ok(PathBuf::from("/tmp").join(format!("{sanitized}-{uid}.lock")))
        }
    }

    pub fn lock_file_path(lock_name: &str) -> Result<PathBuf, String> {
        let xdg = std::env::var_os("XDG_RUNTIME_DIR");
        // SAFETY: `geteuid` has no preconditions and always succeeds.
        let uid = unsafe { libc::geteuid() };
        lock_file_path_for(lock_name, xdg.as_deref(), uid)
    }

    pub struct SingleInstanceGuard {
        file: File,
    }

    impl SingleInstanceGuard {
        pub fn acquire(lock_name: &str) -> Result<Option<Self>, String> {
            let path = lock_file_path(lock_name)?;
            let file = OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(false)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(&path)
                .map_err(|e| format!("failed to open lock file `{}`: {e}", path.display()))?;

            // SAFETY: `file` is open and owns a valid file descriptor for the duration of the call.
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if rc == 0 {
                return Ok(Some(Self { file }));
            }

            let err = io::Error::last_os_error();
            match err.raw_os_error() {
                Some(code) if code == libc::EWOULDBLOCK || code == libc::EAGAIN => Ok(None),
                _ => Err(format!("failed to lock `{}`: {err}", path.display())),
            }
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            // SAFETY: `self.file` owns a valid open file descriptor; intentionally do not unlink
            // the lock file so concurrent waiters never flock different inodes.
            unsafe {
                libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
            }
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::sanitize_lock_name;
    use std::io;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE,
    };
    use windows_sys::Win32::System::Threading::CreateMutexW;

    pub struct SingleInstanceGuard {
        handle: HANDLE,
    }

    impl SingleInstanceGuard {
        pub fn acquire(lock_name: &str) -> Result<Option<Self>, String> {
            let sanitized = sanitize_lock_name(lock_name)?;
            let wide: Vec<u16> = format!("Local\\{sanitized}")
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();

            // SAFETY: `wide` is a valid null-terminated UTF-16 string and `lpmutexattributes` may be null.
            let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
            if handle.is_null() {
                return Err(format!(
                    "CreateMutexW failed for `Local\\{sanitized}`: {}",
                    io::Error::last_os_error()
                ));
            }

            // SAFETY: Called immediately after `CreateMutexW` on the same thread.
            let last_err = unsafe { GetLastError() };
            if last_err == ERROR_ALREADY_EXISTS {
                // SAFETY: `handle` is non-null and owned by this function.
                unsafe {
                    CloseHandle(handle);
                }
                return Ok(None);
            }

            Ok(Some(Self { handle }))
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                // SAFETY: `self.handle` is owned by this guard and closed exactly once on drop.
                unsafe {
                    CloseHandle(self.handle);
                }
            }
        }
    }
}

pub use imp::SingleInstanceGuard;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_LOCK_COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn test_single_instance_guard_blocks_second_acquire_until_drop() {
        let seq = TEST_LOCK_COUNTER.fetch_add(1, Ordering::Relaxed);
        let lock_name = format!("swirl-desktop-ui-test-{}-{seq}", std::process::id());

        let g1 = SingleInstanceGuard::acquire(&lock_name)
            .expect("first acquire should not error")
            .expect("first acquire should obtain the lock");
        let second = SingleInstanceGuard::acquire(&lock_name)
            .expect("second acquire should not error");
        assert!(
            second.is_none(),
            "second acquire must return Ok(None) while held"
        );

        drop(g1);

        let g2 = SingleInstanceGuard::acquire(&lock_name)
            .expect("third acquire after drop should not error")
            .expect("third acquire after drop should obtain the lock");
        drop(g2);

        #[cfg(unix)]
        if let Ok(path) = imp::lock_file_path(&lock_name) {
            let _ = std::fs::remove_file(path);
        }
    }

    #[cfg(unix)]
    #[test]
    fn test_unix_tmp_fallback_lock_path_includes_uid_and_permissions() {
        use std::ffi::OsStr;
        use std::os::unix::fs::PermissionsExt;
        use std::path::PathBuf;

        // SAFETY: `geteuid` has no preconditions and always succeeds.
        let uid = unsafe { libc::geteuid() };
        let unset = imp::lock_file_path_for("swirl-uid-test", None, uid)
            .expect("unset XDG_RUNTIME_DIR should succeed");
        assert_eq!(unset, PathBuf::from(format!("/tmp/swirl-uid-test-{uid}.lock")));

        let empty = imp::lock_file_path_for("swirl-uid-test", Some(OsStr::new("")), uid)
            .expect("empty XDG_RUNTIME_DIR should succeed");
        assert_eq!(empty, PathBuf::from(format!("/tmp/swirl-uid-test-{uid}.lock")));

        let xdg = imp::lock_file_path_for(
            "swirl-uid-test",
            Some(OsStr::new("/run/user/1234")),
            1234,
        )
        .expect("explicit XDG_RUNTIME_DIR should succeed");
        assert_eq!(xdg, PathBuf::from("/run/user/1234/swirl-uid-test.lock"));

        let seq = TEST_LOCK_COUNTER.fetch_add(1, Ordering::Relaxed);
        let lock_name = format!("swirl-desktop-ui-perms-{}-{seq}", std::process::id());
        let path = imp::lock_file_path(&lock_name).expect("lock path");
        let guard = SingleInstanceGuard::acquire(&lock_name)
            .expect("acquire should not error")
            .expect("acquire should succeed");
        let mode = std::fs::metadata(&path).expect("metadata").permissions().mode();
        assert_eq!(mode & 0o077, 0, "lock file must not be group/world accessible: {mode:o}");
        drop(guard);
        let _ = std::fs::remove_file(path);
    }
}

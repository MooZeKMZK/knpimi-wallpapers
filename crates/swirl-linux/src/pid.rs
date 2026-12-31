use std::env;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const DAEMON_PROCESS_NAME: &str = "swirl-wallpaper";
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReloadStatus {
    /// Sent `SIGHUP` to a verified running daemon PID.
    Reloaded(u32),
    /// No live daemon process found (missing/stale/invalid/own PID).
    NotRunning,
    /// PID file pointed to a live process that does not match the expected binary; not signaled.
    SkippedUnrelated(u32),
}

fn default_pid_path_from(xdg_runtime_dir: Option<OsString>, uid: u32) -> PathBuf {
    if let Some(dir) = xdg_runtime_dir {
        if !dir.is_empty() {
            return PathBuf::from(dir).join("swirl-wallpaper.pid");
        }
    }
    PathBuf::from(format!("/tmp/swirl-wallpaper-{uid}.pid"))
}

/// Resolves `$XDG_RUNTIME_DIR/swirl-wallpaper.pid`, falling back to
/// `/tmp/swirl-wallpaper-<uid>.pid`.
pub fn default_pid_path() -> PathBuf {
    let uid = unsafe { libc::geteuid() };
    default_pid_path_from(env::var_os("XDG_RUNTIME_DIR"), uid)
}

/// RAII guard for the wallpaper daemon PID file. Writes the current PID atomically on creation
/// and removes the file on drop only if it still holds this process's PID.
pub struct PidFile {
    path: PathBuf,
    pid: u32,
}

impl PidFile {
    pub fn create_default() -> io::Result<Self> {
        Self::create(default_pid_path())
    }

    pub fn create(path: PathBuf) -> io::Result<Self> {
        let pid = std::process::id();
        let parent = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        fs::create_dir_all(parent)?;

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("swirl-wallpaper.pid");
        let (mut file, tmp_path) = create_unique_tmp_file(parent, file_name, pid)?;
        let payload = format!("{pid}\n");

        let write_result = file
            .write_all(payload.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }
        if let Err(err) = fs::rename(&tmp_path, &path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        Ok(Self { path, pid })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }
}

impl Drop for PidFile {
    fn drop(&mut self) {
        if let Ok(contents) = fs::read_to_string(&self.path) {
            if contents.trim().parse::<u32>().ok() == Some(self.pid) {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

fn create_unique_tmp_file(
    parent: &Path,
    file_name: &str,
    pid: u32,
) -> io::Result<(fs::File, PathBuf)> {
    for _ in 0..100 {
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_path = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp_path)
        {
            Ok(file) => return Ok((file, tmp_path)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "failed to create unique temporary PID file",
    ))
}

fn is_process_zombie(pid: u32) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some(close_paren) = stat.rfind(')') else {
        return false;
    };
    let state = stat[close_paren + 1..].trim_start().chars().next();
    matches!(state, Some('Z' | 'X' | 'x'))
}

fn is_process_alive(pid: u32) -> bool {
    if pid <= 1 || pid > i32::MAX as u32 {
        return false;
    }
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    if rc != 0 {
        return false;
    }
    !is_process_zombie(pid)
}

fn process_matches_name(pid: u32, expected_name: &str) -> bool {
    if expected_name.is_empty() {
        return false;
    }
    let expected_comm: String = expected_name.chars().take(15).collect();
    let comm_matches = fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|s| s.trim() == expected_comm)
        .unwrap_or(false);
    let exe_matches = fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .map(|name| {
            let clean = name.strip_suffix(" (deleted)").unwrap_or(&name);
            clean == expected_name
        })
        .unwrap_or(false);
    comm_matches || exe_matches
}

/// Safely reads `pid_path`, verifies the PID is live, not this process, and matches
/// `expected_name` via `/proc/<pid>/comm` or `/proc/<pid>/exe`, and only then sends `SIGHUP`.
pub fn send_sighup_if_matching(pid_path: &Path, expected_name: &str) -> ReloadStatus {
    let Ok(contents) = fs::read_to_string(pid_path) else {
        return ReloadStatus::NotRunning;
    };
    let Ok(pid) = contents.trim().parse::<u32>() else {
        return ReloadStatus::NotRunning;
    };
    if pid <= 1 || pid > i32::MAX as u32 || pid == std::process::id() {
        return ReloadStatus::NotRunning;
    }
    if !is_process_alive(pid) {
        return ReloadStatus::NotRunning;
    }
    if !process_matches_name(pid, expected_name) {
        return ReloadStatus::SkippedUnrelated(pid);
    }

    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGHUP) };
    if rc == 0 {
        ReloadStatus::Reloaded(pid)
    } else {
        ReloadStatus::NotRunning
    }
}

/// Safely sends `SIGHUP` to a running `swirl-wallpaper` daemon recorded in `pid_path`.
pub fn reload_running_daemon(pid_path: &Path) -> ReloadStatus {
    send_sighup_if_matching(pid_path, DAEMON_PROCESS_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use tempfile::TempDir;

    #[test]
    fn test_default_pid_path_xdg_and_fallback() {
        let with_xdg = default_pid_path_from(Some(OsString::from("/run/user/1000")), 1000);
        assert_eq!(with_xdg, PathBuf::from("/run/user/1000/swirl-wallpaper.pid"));

        let empty_xdg = default_pid_path_from(Some(OsString::from("")), 1000);
        assert_eq!(empty_xdg, PathBuf::from("/tmp/swirl-wallpaper-1000.pid"));

        let no_xdg = default_pid_path_from(None, 4242);
        assert_eq!(no_xdg, PathBuf::from("/tmp/swirl-wallpaper-4242.pid"));
    }

    #[test]
    fn test_pid_file_raii_removes_only_matching_pid() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("nested").join("swirl-wallpaper.pid");

        {
            let guard = PidFile::create(path.clone()).expect("create pid file");
            assert_eq!(guard.path(), path.as_path());
            assert_eq!(guard.pid(), std::process::id());
            let content = fs::read_to_string(&path).expect("read pid file");
            assert_eq!(content.trim(), std::process::id().to_string());
        }
        assert!(!path.exists(), "PID file should be removed on drop");

        // If overwritten by another instance, Drop must NOT delete the newer PID file.
        {
            let _guard = PidFile::create(path.clone()).expect("create pid file");
            fs::write(&path, "99999999\n").expect("overwrite pid file");
        }
        assert!(
            path.exists(),
            "PID file owned by a different PID must be preserved on drop"
        );
        assert_eq!(fs::read_to_string(&path).expect("read").trim(), "99999999");
    }

    #[test]
    fn test_reload_rejects_invalid_self_and_unrelated_processes() {
        let dir = TempDir::new().expect("tempdir");
        let pid_path = dir.path().join("swirl-wallpaper.pid");

        // Missing PID file -> NotRunning
        assert_eq!(reload_running_daemon(&pid_path), ReloadStatus::NotRunning);

        // Invalid / special PIDs -> NotRunning
        for raw in ["not-a-pid", "0", "1", "-5", "999999999999"] {
            fs::write(&pid_path, raw).expect("write bad pid");
            assert_eq!(reload_running_daemon(&pid_path), ReloadStatus::NotRunning);
        }

        // Own PID -> NotRunning (must NEVER signal self)
        fs::write(&pid_path, format!("{}\n", std::process::id())).expect("write self pid");
        assert_eq!(reload_running_daemon(&pid_path), ReloadStatus::NotRunning);

        // Unrelated live child process -> SkippedUnrelated (child stays alive)
        let mut child = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        let child_pid = child.id();
        fs::write(&pid_path, format!("{child_pid}\n")).expect("write child pid");

        assert_eq!(
            reload_running_daemon(&pid_path),
            ReloadStatus::SkippedUnrelated(child_pid)
        );
        assert!(
            child.try_wait().expect("try_wait").is_none(),
            "unrelated child must not be terminated by SIGHUP"
        );

        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(reload_running_daemon(&pid_path), ReloadStatus::NotRunning);
    }
}

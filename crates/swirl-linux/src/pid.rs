use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadAllStatus {
    /// Sent `SIGHUP` to one or more verified running daemon PIDs (sorted, deduplicated).
    Reloaded(Vec<u32>),
    /// No live matching daemon process found.
    NotRunning,
}

#[derive(Debug)]
pub enum LockError {
    /// Another daemon instance already owns the lock (with its PID if known).
    AlreadyRunning(Option<u32>),
    /// Underlying filesystem error creating or locking the PID/lock file.
    Io(io::Error),
}

impl fmt::Display for LockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LockError::AlreadyRunning(Some(pid)) => write!(
                f,
                "another swirl-wallpaper daemon is already running (pid {pid}); use `swirl-wallpaper set` to update settings live, or stop the existing daemon first"
            ),
            LockError::AlreadyRunning(None) => write!(
                f,
                "another swirl-wallpaper daemon is already running; use `swirl-wallpaper set` to update settings live, or stop the existing daemon first"
            ),
            LockError::Io(err) => write!(f, "failed to acquire daemon lock: {err}"),
        }
    }
}

impl std::error::Error for LockError {}

fn lock_path_for(pid_path: &Path) -> PathBuf {
    if pid_path.extension().and_then(|e| e.to_str()) == Some("pid") {
        pid_path.with_extension("lock")
    } else {
        let mut os = pid_path.as_os_str().to_os_string();
        os.push(".lock");
        PathBuf::from(os)
    }
}

fn read_live_pid_from_file(pid_path: &Path) -> Option<u32> {
    let contents = fs::read_to_string(pid_path).ok()?;
    let pid = contents.trim().parse::<u32>().ok()?;
    if is_process_alive(pid) {
        Some(pid)
    } else {
        None
    }
}

fn write_pid_file_atomic(path: &Path, pid: u32) -> io::Result<()> {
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
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(())
}

/// Exclusive single-instance daemon lock backed by `flock(LOCK_EX | LOCK_NB)` on a sibling
/// `.lock` file plus atomic PID file management.
#[derive(Debug)]
pub struct DaemonLock {
    pid_path: PathBuf,
    _lock_file: File,
    pid_written: Option<u32>,
}

impl DaemonLock {
    pub fn acquire_default() -> Result<Self, LockError> {
        Self::acquire(default_pid_path())
    }

    pub fn acquire(pid_path: PathBuf) -> Result<Self, LockError> {
        Self::acquire_for_name(pid_path, DAEMON_PROCESS_NAME)
    }

    pub fn acquire_for_name(pid_path: PathBuf, expected_name: &str) -> Result<Self, LockError> {
        let parent = match pid_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        fs::create_dir_all(parent).map_err(LockError::Io)?;

        let lock_path = lock_path_for(&pid_path);
        let lock_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(&lock_path)
            .map_err(LockError::Io)?;

        let rc = unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::WouldBlock {
                return Err(LockError::AlreadyRunning(read_live_pid_from_file(&pid_path)));
            }
            return Err(LockError::Io(err));
        }

        // Defense-in-depth: detect an older (pre-flock) daemon that owns pid_path without a lock.
        if let Some(existing_pid) = read_live_pid_from_file(&pid_path) {
            if existing_pid != std::process::id()
                && process_matches_name(existing_pid, expected_name)
                && read_proc_cmdline(existing_pid)
                    .map(|args| is_daemon_cmdline(&args))
                    .unwrap_or(true)
            {
                return Err(LockError::AlreadyRunning(Some(existing_pid)));
            }
        }

        Ok(Self {
            pid_path,
            _lock_file: lock_file,
            pid_written: None,
        })
    }

    pub fn write_pid(&mut self) -> io::Result<u32> {
        let pid = std::process::id();
        write_pid_file_atomic(&self.pid_path, pid)?;
        self.pid_written = Some(pid);
        Ok(pid)
    }

    pub fn pid_path(&self) -> &Path {
        &self.pid_path
    }
}

impl Drop for DaemonLock {
    fn drop(&mut self) {
        if let Some(pid) = self.pid_written {
            if let Ok(contents) = fs::read_to_string(&self.pid_path) {
                if contents.trim().parse::<u32>().ok() == Some(pid) {
                    let _ = fs::remove_file(&self.pid_path);
                }
            }
        }
        unsafe {
            let _ = libc::flock(self._lock_file.as_raw_fd(), libc::LOCK_UN);
        }
    }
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
        write_pid_file_atomic(&path, pid)?;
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

const VALUE_FLAGS: &[&str] = &[
    "--config",
    "--backend",
    "--fps",
    "--preset",
    "--shape",
    "--color-from",
    "--color-to",
    "--brand",
    "--lang",
    "--layout",
    "--position",
    "--scale",
    "--opacity",
    "--pixel-size",
    "--max-dim",
    "--speed",
    "--size",
    "--time",
];

pub(crate) fn is_daemon_cmdline(args: &[String]) -> bool {
    if args.is_empty() {
        return false;
    }
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        let s = arg.as_str();
        if s == "--" {
            break;
        }
        if s == "--preview"
            || s == "--render-frame"
            || s.starts_with("--render-frame=")
            || s == "--help"
            || s == "-h"
            || s == "--version"
            || s == "-V"
        {
            return false;
        }
        if VALUE_FLAGS.contains(&s) {
            let _ = iter.next();
            continue;
        }
        if s.starts_with('-') {
            continue;
        }
        if matches!(s, "set" | "show" | "settings" | "help") {
            return false;
        }
    }
    true
}

fn read_proc_cmdline(pid: u32) -> Option<Vec<String>> {
    let raw = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if raw.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = raw
        .split(|&b| b == 0)
        .map(|slice| String::from_utf8_lossy(slice).into_owned())
        .collect();
    if parts.last().is_some_and(|s| s.is_empty()) {
        parts.pop();
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

fn read_proc_env_var(pid: u32, key: &str) -> Option<OsString> {
    let raw = fs::read(format!("/proc/{pid}/environ")).ok()?;
    let prefix = key.as_bytes();
    for entry in raw.split(|&b| b == 0) {
        if entry.len() > prefix.len()
            && entry.starts_with(prefix)
            && entry[prefix.len()] == b'='
        {
            return Some(OsString::from_vec(entry[prefix.len() + 1..].to_vec()));
        }
    }
    None
}

pub(crate) fn runtime_dir_compatible(
    caller_xdg: Option<&OsStr>,
    daemon_xdg: Option<&OsStr>,
) -> bool {
    let caller = caller_xdg.filter(|s| !s.is_empty());
    let daemon = daemon_xdg.filter(|s| !s.is_empty());
    match caller {
        None => true,
        Some(c) => daemon == Some(c),
    }
}

fn find_running_daemons_in_proc(
    expected_name: &str,
    my_uid: u32,
    my_pid: u32,
    caller_xdg: Option<&OsStr>,
) -> Vec<u32> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        if pid <= 1 || pid > i32::MAX as u32 || pid == my_pid {
            continue;
        }
        let Ok(meta) = fs::metadata(entry.path()) else {
            continue;
        };
        if meta.uid() != my_uid {
            continue;
        }
        if !process_matches_name(pid, expected_name) || !is_process_alive(pid) {
            continue;
        }
        let Some(cmdline) = read_proc_cmdline(pid) else {
            continue;
        };
        if !is_daemon_cmdline(&cmdline) {
            continue;
        }
        let daemon_xdg = read_proc_env_var(pid, "XDG_RUNTIME_DIR");
        if !runtime_dir_compatible(caller_xdg, daemon_xdg.as_deref()) {
            continue;
        }
        found.push(pid);
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// Safely reloads all verified running daemons matching `expected_name` via `pid_path` and `/proc`.
pub fn reload_matching_daemons(
    pid_path: &Path,
    expected_name: &str,
    caller_xdg_runtime_dir: Option<&OsStr>,
) -> ReloadAllStatus {
    let my_pid = std::process::id();
    let my_uid = unsafe { libc::geteuid() };
    let mut targets = Vec::new();

    if let Some(pid) = read_live_pid_from_file(pid_path) {
        if pid != my_pid
            && process_matches_name(pid, expected_name)
            && read_proc_cmdline(pid)
                .map(|args| is_daemon_cmdline(&args))
                .unwrap_or(true)
        {
            targets.push(pid);
        }
    }

    targets.extend(find_running_daemons_in_proc(
        expected_name,
        my_uid,
        my_pid,
        caller_xdg_runtime_dir,
    ));
    targets.sort_unstable();
    targets.dedup();

    let mut reloaded = Vec::new();
    for pid in targets {
        let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGHUP) };
        if rc == 0 {
            reloaded.push(pid);
        }
    }

    if reloaded.is_empty() {
        ReloadAllStatus::NotRunning
    } else {
        ReloadAllStatus::Reloaded(reloaded)
    }
}

/// Safely sends `SIGHUP` to all verified running `swirl-wallpaper` daemons for the current user.
pub fn reload_running_daemons(pid_path: &Path) -> ReloadAllStatus {
    let caller_xdg = env::var_os("XDG_RUNTIME_DIR");
    reload_matching_daemons(pid_path, DAEMON_PROCESS_NAME, caller_xdg.as_deref())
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

    #[test]
    fn test_daemon_lock_prevents_second_instance_and_preserves_pid_file() {
        let dir = TempDir::new().expect("tempdir");
        let pid_path = dir.path().join("swirl-wallpaper.pid");

        let mut first = DaemonLock::acquire(pid_path.clone()).expect("first lock should succeed");
        let my_pid = first.write_pid().expect("write first pid");
        assert_eq!(
            fs::read_to_string(&pid_path).expect("read pid").trim(),
            my_pid.to_string()
        );

        // Second acquisition while first lock is held must fail with AlreadyRunning(Some(my_pid))
        // and must NEVER overwrite or delete the active PID file.
        let second = DaemonLock::acquire(pid_path.clone());
        match second {
            Err(LockError::AlreadyRunning(existing)) => {
                assert_eq!(existing, Some(my_pid));
            }
            Err(LockError::Io(err)) => panic!("expected AlreadyRunning, got Io({err})"),
            Ok(_) => panic!("second DaemonLock::acquire must fail while first is held"),
        }
        assert!(
            pid_path.exists(),
            "failed second lock attempt must not delete active PID file"
        );
        assert_eq!(
            fs::read_to_string(&pid_path).expect("read pid after second").trim(),
            my_pid.to_string()
        );

        // Dropping the first lock cleans up the PID file and releases the lock so a new
        // daemon can acquire cleanly.
        drop(first);
        assert!(!pid_path.exists(), "PID file should be removed when holder drops");

        let mut third = DaemonLock::acquire(pid_path.clone())
            .expect("lock acquisition should succeed after first drops");
        third.write_pid().expect("write third pid");
        assert!(pid_path.exists());
        drop(third);
        assert!(!pid_path.exists());
    }

    #[test]
    fn test_daemon_lock_detects_preexisting_live_pid_without_lock_file() {
        let dir = TempDir::new().expect("tempdir");
        let pid_path = dir.path().join("swirl-wallpaper.pid");

        // Simulate a legacy (pre-flock) running daemon that wrote pid_path without holding .lock.
        let mut child = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn child");
        let child_pid = child.id();
        let child_comm = fs::read_to_string(format!("/proc/{child_pid}/comm"))
            .expect("read comm")
            .trim()
            .to_string();
        fs::write(&pid_path, format!("{child_pid}\n")).expect("write legacy pid");

        let res = DaemonLock::acquire_for_name(pid_path.clone(), &child_comm);
        let _ = child.kill();
        let _ = child.wait();

        assert!(
            matches!(res, Err(LockError::AlreadyRunning(Some(p))) if p == child_pid),
            "expected AlreadyRunning(Some({child_pid})), got {res:?}"
        );
    }

    #[test]
    fn test_is_daemon_cmdline_filters_subcommands_and_non_daemon_modes() {
        let s = |items: &[&str]| items.iter().map(|v| (*v).to_string()).collect::<Vec<_>>();

        // Daemon invocations -> true
        assert!(is_daemon_cmdline(&s(&["/home/user/.local/bin/swirl-wallpaper"])));
        assert!(is_daemon_cmdline(&s(&["swirl-wallpaper", "--no-tray"])));
        assert!(is_daemon_cmdline(&s(&["swirl-wallpaper", "--position", "bottom_right"])));
        assert!(is_daemon_cmdline(&s(&["swirl-wallpaper", "--config", "/tmp/set/config.toml"])));
        assert!(is_daemon_cmdline(&s(&["swirl-wallpaper", "--config", "show", "--preset", "webdev"])));

        // Non-daemon invocations -> false
        assert!(!is_daemon_cmdline(&s(&[])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "set", "--preset", "cybersec"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "--config", "/tmp/c.toml", "set"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "show"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "settings"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "--config", "/tmp/c.toml", "settings"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "help"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "--preview", "--size", "1280x720"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "--render-frame", "out.png"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "--render-frame=out.png"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "--help"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "-h"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "--version"])));
        assert!(!is_daemon_cmdline(&s(&["swirl-wallpaper", "-V"])));
    }

    #[test]
    fn test_runtime_dir_compatibility_isolates_different_sessions() {
        let run1 = OsStr::new("/run/user/1000");
        let run2 = OsStr::new("/tmp/isolated-test-runtime");
        let empty = OsStr::new("");

        assert!(runtime_dir_compatible(Some(run1), Some(run1)));
        assert!(runtime_dir_compatible(None, Some(run1)));
        assert!(runtime_dir_compatible(Some(empty), Some(run1)));
        assert!(runtime_dir_compatible(None, None));
        assert!(!runtime_dir_compatible(Some(run2), Some(run1)));
        assert!(!runtime_dir_compatible(Some(run2), None));
        assert!(!runtime_dir_compatible(Some(run2), Some(empty)));
    }

    #[test]
    fn test_reload_matching_daemons_discovers_via_proc_when_pid_file_missing_and_isolates_xdg() {
        use std::thread;
        use std::time::{Duration, Instant};

        let dir = TempDir::new().expect("tempdir");
        let other_dir = TempDir::new().expect("other tempdir");
        let missing_pid_path = dir.path().join("swirl-wallpaper.pid");

        let py_script = r#"
import os, signal, sys, time
def on_hup(_sig, _frame):
    with open(os.environ["MARKER"], "w") as f:
        f.write("hup\n")
    sys.exit(0)
signal.signal(signal.SIGHUP, on_hup)
with open(os.environ["READY"], "w") as f:
    f.write("ready\n")
while True:
    time.sleep(0.05)
"#;

        let spawn_trapper = |name: &str, xdg_dir: &Path, extra_args: &[&str]| {
            let ready = dir.path().join(format!("{name}.ready"));
            let marker = dir.path().join(format!("{name}.hup"));
            let mut cmd = Command::new("python3");
            cmd.env("XDG_RUNTIME_DIR", xdg_dir)
                .env("READY", &ready)
                .env("MARKER", &marker)
                .args(["-c", py_script])
                .args(extra_args);
            let mut child = cmd.spawn().expect("spawn python3 trapper");
            let start = Instant::now();
            while !ready.exists() {
                if start.elapsed() > Duration::from_secs(3) {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("{name} did not become ready");
                }
                thread::sleep(Duration::from_millis(15));
            }
            (child, marker)
        };

        // Two live daemon-like children in `dir` + one `--preview` child in `dir` + one child in `other_dir`.
        let (mut d1, m1) = spawn_trapper("d1", dir.path(), &[]);
        let (mut d2, m2) = spawn_trapper("d2", dir.path(), &["--position", "bottom_right"]);
        let (mut preview_child, m_preview) = spawn_trapper("preview", dir.path(), &["--preview"]);
        let (mut other_child, m_other) = spawn_trapper("other", other_dir.path(), &[]);

        let comm = fs::read_to_string(format!("/proc/{}/comm", d1.id()))
            .expect("read comm")
            .trim()
            .to_string();

        // PID file does NOT exist at all -> /proc fallback must find and reload BOTH d1 and d2,
        // while leaving preview_child and other_child completely untouched!
        assert!(!missing_pid_path.exists());
        let status = reload_matching_daemons(&missing_pid_path, &comm, Some(dir.path().as_os_str()));

        let mut expected_pids = vec![d1.id(), d2.id()];
        expected_pids.sort_unstable();

        // Wait for d1 and d2 to handle SIGHUP and exit cleanly (only if status signaled them).
        let mut d1_exited = false;
        let mut d2_exited = false;
        if status == ReloadAllStatus::Reloaded(expected_pids.clone()) {
            for (child, exited) in [(&mut d1, &mut d1_exited), (&mut d2, &mut d2_exited)] {
                let start = Instant::now();
                loop {
                    if let Some(st) = child.try_wait().expect("try_wait") {
                        assert!(st.success(), "trapper should exit 0 on SIGHUP");
                        *exited = true;
                        break;
                    }
                    if start.elapsed() > Duration::from_secs(3) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(15));
                }
            }
            thread::sleep(Duration::from_millis(100));
        }

        let preview_alive = preview_child.try_wait().expect("try_wait preview").is_none();
        let other_alive = other_child.try_wait().expect("try_wait other").is_none();
        for mut child in [d1, d2, preview_child, other_child] {
            let _ = child.kill();
            let _ = child.wait();
        }

        assert_eq!(status, ReloadAllStatus::Reloaded(expected_pids));
        assert!(d1_exited && m1.exists(), "d1 should have received SIGHUP");
        assert!(d2_exited && m2.exists(), "d2 should have received SIGHUP");
        assert!(preview_alive && !m_preview.exists(), "--preview child must NOT receive SIGHUP");
        assert!(other_alive && !m_other.exists(), "other XDG_RUNTIME_DIR child must NOT receive SIGHUP");
    }
}

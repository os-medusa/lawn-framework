// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::*;
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    io::Read,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{OpenOptionsExt, PermissionsExt},
        process::CommandExt,
    },
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};
const REFRESH: Duration = Duration::from_secs(3);
const DEADLINE: Duration = Duration::from_secs(10);
#[derive(Default)]
struct Listing {
    checked: Option<Instant>,
    mtimes: Vec<Option<SystemTime>>,
    handlers: HashMap<String, Vec<String>>,
}
pub(super) struct Handlers {
    dirs: Vec<PathBuf>,
    listing: Mutex<Listing>,
}
impl Handlers {
    pub(super) fn new(dirs: Vec<PathBuf>) -> Self {
        Self {
            dirs,
            listing: Default::default(),
        }
    }
    pub(super) fn command(&self, mime: &str) -> Option<Vec<String>> {
        let mut st = self.listing.lock().unwrap_or_else(|e| e.into_inner());
        if st.checked.is_none_or(|t| t.elapsed() >= REFRESH) {
            st.checked = Some(Instant::now());
            let stamp = self
                .dirs
                .iter()
                .map(|d| d.metadata().and_then(|m| m.modified()).ok())
                .collect::<Vec<_>>();
            if stamp != st.mtimes {
                st.mtimes = stamp;
                st.handlers.clear();
                for dir in &self.dirs {
                    let Ok(rd) = dir.read_dir() else { continue };
                    let mut f = rd
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.extension() == Some(OsStr::new("thumbnailer")) && p.is_file())
                        .collect::<Vec<_>>();
                    f.sort();
                    for path in f {
                        if let Some((cmd, types)) = entry(&path) {
                            for ty in types {
                                st.handlers
                                    .entry(canonical(&ty).into())
                                    .or_insert_with(|| cmd.clone());
                            }
                        }
                    }
                }
            }
        }
        st.handlers.get(canonical(mime)).cloned()
    }
}
fn words(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut w = String::new();
    let mut quoted = false;
    let mut quotes = 0;
    let mut any = false;
    for c in s.chars() {
        if c == '"' {
            quotes += 1;
            if quotes == 3 {
                quotes = 0;
                w.push('"');
            }
            continue;
        }
        if quotes == 1 {
            quoted = !quoted;
        }
        quotes = 0;
        if !quoted && c.is_ascii_whitespace() {
            if any || !w.is_empty() {
                out.push(std::mem::take(&mut w));
            }
            any = false;
        } else {
            w.push(c);
            any = true;
        }
    }
    if any || !w.is_empty() {
        out.push(w);
    }
    out
}
fn resolve(p: &str) -> Option<PathBuf> {
    if p.is_empty() {
        return None;
    }
    let path = Path::new(p);
    if path.is_absolute() {
        let m = path.metadata().ok()?;
        (m.is_file() && m.permissions().mode() & 0o111 != 0).then(|| path.to_owned())
    } else if p.contains('/') {
        None
    } else {
        // XDG TryExec/Exec uses the process PATH. Lawn's generic lookup
        // uses fixed desktop directories; let it validate each absolute
        // candidate, without ever searching the document or working directory.
        if let Some(search) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&search).filter(|d| d.is_absolute()) {
                let candidate = dir.join(p);
                if candidate.is_file()
                    && let Some(found) = candidate
                        .to_str()
                        .and_then(lawn_toolkit::base::paths::find_executable)
                {
                    return Some(found);
                }
            }
            None
        } else {
            lawn_toolkit::base::paths::find_executable(p).filter(|path| path.is_file())
        }
    }
}
fn entry(p: &Path) -> Option<(Vec<String>, Vec<String>)> {
    let data = std::fs::read_to_string(p).ok()?;
    let (mut group, mut exec, mut probe, mut mime) = (false, "", "", "");
    for line in data.lines().map(str::trim) {
        if line.starts_with('[') {
            group = line == "[Thumbnailer Entry]";
            continue;
        }
        if !group || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "Exec" => exec = v.trim(),
                "TryExec" => probe = v.trim(),
                "MimeType" => mime = v.trim(),
                _ => {}
            }
        }
    }
    let argv = words(exec);
    resolve(argv.first()?)?;
    if !probe.is_empty() {
        resolve(probe)?;
    }
    Some((
        argv,
        mime.split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
    ))
}
fn expand(s: &str, input: &Path, output: &Path, size: i32) -> OsString {
    let mut out = Vec::new();
    let mut chars = s.as_bytes().iter().copied();
    while let Some(b) = chars.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        match chars.next() {
            None | Some(b'%') => out.push(b'%'),
            Some(b'i') => out.extend(input.as_os_str().as_bytes()),
            Some(b'u') => out.extend(crate::Url::from_local_file(input).to_string().into_bytes()),
            Some(b'o') => out.extend(output.as_os_str().as_bytes()),
            Some(b's') => out.extend(size.to_string().bytes()),
            _ => {}
        }
    }
    OsString::from_vec(out)
}
// Observe the group leader without reaping it. Even a wrapper that exits
// immediately can have a live child writing into our temporary directory.
// Keep the leader's PID reserved while signaling its private process group.
// Child is owned exclusively here: no process-global SIGCHLD auto-reaper or
// separate waitpid(-1) consumer may reap it. This is a process-group timeout,
// not a sandbox: a helper deliberately entering another group/session or
// gaining credentials we cannot signal is outside this contract.
fn wait_for_generator(mut child: std::process::Child, deadline: Duration) -> bool {
    let start = Instant::now();
    let pid = child.id();
    loop {
        let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
        // SAFETY: pid identifies our spawned, unreaped group leader;
        // waitid writes a siginfo_t and WNOWAIT keeps it waitable.
        let result = unsafe {
            libc::waitid(
                libc::P_PID,
                pid,
                info.as_mut_ptr(),
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if result == 0 {
            // Linux supplies si_pid == 0 for a non-blocking wait with no event.
            if unsafe { info.assume_init().si_pid() != 0 } {
                // Leader is already terminal. Stop lingering descendants
                // before releasing its identity; preserve the leader's status.
                let cleaned = kill_generator_group(pid);
                return child.wait().is_ok_and(|s| s.success()) && cleaned;
            }
            if start.elapsed() >= deadline {
                cancel_generator(child);
                return false;
            }
        } else {
            let error = std::io::Error::last_os_error();
            if error.kind() != std::io::ErrorKind::Interrupted || start.elapsed() >= deadline {
                // Only signal if try_wait proves Child is still ours.
                // If it was reaped, its numeric ID is no longer safe to use.
                if matches!(child.try_wait(), Ok(None)) {
                    cancel_generator(child);
                }
                return false;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn kill_generator_group(pid: u32) -> bool {
    // The sole caller owns the not-yet-reaped leader. Its PID is reserved.
    let result = unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}
fn cancel_generator(mut child: std::process::Child) {
    // Signal the known group and the still-owned leader (also covering a
    // leader which moved groups). No process-table walk or unrelated PIDs.
    let _ = kill_generator_group(child.id());
    let _ = child.kill();
    // An uninterruptible kernel wait or a denied signal must not turn the
    // thumbnail's timeout into an unbounded caller-side wait. Ordinarily the
    // leader is immediately reapable; exceptionally let a dedicated waiter
    // reap it if/when it exits. No additional signals are sent after reaping.
    let limit = Instant::now() + Duration::from_millis(250);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) if Instant::now() < limit => {}
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted && Instant::now() < limit => {}
            Err(e) if e.raw_os_error() == Some(libc::ECHILD) => return,
            _ => break,
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = std::thread::Builder::new()
        .name("lawn-thumbnail-reaper".into())
        .spawn(move || {
            let _ = child.wait();
        });
}
pub(super) fn run(cmd: &[String], input: &Path, size: Size) -> Option<Bitmap<'static>> {
    let prog = resolve(cmd.first()?)?;
    let input = std::path::absolute(input).ok()?;
    let dir = tempfile::Builder::new()
        .prefix("lawn-thumbnail-")
        .tempdir()
        .ok()?;
    let output = dir.path().join("thumbnail.png");
    let child = Command::new(prog)
        .args(
            cmd[1..]
                .iter()
                .map(|s| expand(s, &input, &output, size.width.max(size.height))),
        )
        .current_dir(dir.path())
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if !wait_for_generator(child, DEADLINE) {
        return None;
    }
    // Validate the opened object, not an earlier pathname lookup. An
    // external generator can replace its output before this read.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&output)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return None;
    }
    let mut bytes = vec![];
    file.take(64 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 64 * 1024 * 1024 {
        return None;
    }
    let mut bmp = Bitmap::decode(&bytes);
    if bmp.is_null() {
        return None;
    }
    if bmp.width() > size.width || bmp.height() > size.height {
        let s = scaled_size(bmp.size(), size, Scaling::Fit);
        bmp = bmp.scaled(s.width, s.height, true);
    }
    Some(bmp)
}

#[cfg(test)]
mod process_tests {
    use super::cancel_generator;
    use std::process::{Command, Stdio};

    #[test]
    fn cancellation_falls_back_to_its_owned_leader() {
        // Deliberately do not create a new group. The child's live PID is
        // reserved and is NOT any process-group ID in this test.
        let child = Command::new("sleep")
            .arg("63")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let pgid = unsafe { libc::getpgid(pid) };
        assert!(pgid > 0 && pgid != pid);
        cancel_generator(child);
        // The synthetic leader is a direct Child, so the normal fallback
        // must kill AND reap it, not just schedule an asynchronous signal.
        let mut status = 0;
        assert_eq!(
            unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) },
            -1
        );
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
    }
}

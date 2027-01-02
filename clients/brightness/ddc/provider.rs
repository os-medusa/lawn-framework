// SPDX-License-Identifier: BSD-3-Clause
use super::super::{BrightnessError as E, Result};
use super::route::Target;
use async_process::{Command, Stdio};
use futures_lite::{AsyncReadExt, future};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{MetadataExt, OpenOptionsExt},
            process::CommandExt,
        },
    },
    sync::Arc,
    time::Duration,
};

const TOOL: &str = "/usr/bin/ddcutil";
const AUDITED_VERSION: &[u8] = b"3.0.2\n";
const MAX_OUTPUT: u64 = 4096;
const TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone)]
pub(super) struct Provider {
    // Keep the exact executable open across the version check/get/set. An
    // upgrade at the package path cannot replace what is actually executed.
    file: Arc<File>,
    stamp: (u64, u64, i64, i64),
}
impl PartialEq for Provider {
    fn eq(&self, rhs: &Self) -> bool {
        self.stamp == rhs.stamp
    }
}
impl Eq for Provider {}

fn stamp(m: &fs::Metadata) -> (u64, u64, i64, i64) {
    (m.dev(), m.ino(), m.ctime(), m.ctime_nsec())
}
impl Provider {
    pub(super) async fn resolve() -> Result<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(TOOL)
            .map_err(|_| E::Unavailable)?;
        let m = file.metadata().map_err(|_| E::Unavailable)?;
        if !m.is_file() || m.uid() != 0 || m.mode() & 0o6022 != 0 || m.mode() & 0o111 == 0 {
            return Err(E::Unavailable);
        }
        let mut magic = [0; 4];
        file.read_exact(&mut magic).map_err(|_| E::Unavailable)?;
        if magic != *b"\x7fELF" {
            return Err(E::Unavailable);
        }
        let helper = Self {
            file: Arc::new(file),
            stamp: stamp(&m),
        };
        let mut cmd = helper.command()?;
        cmd.arg("--version");
        if execute(cmd, false).await? != AUDITED_VERSION || !helper.current() {
            return Err(E::Unavailable);
        }
        Ok(helper)
    }
    pub(super) fn current(&self) -> bool {
        fs::symlink_metadata(TOOL).is_ok_and(|m| stamp(&m) == self.stamp)
            && self.file.metadata().is_ok_and(|m| stamp(&m) == self.stamp)
    }
    fn command(&self) -> Result<Command> {
        if !self.current() {
            return Err(E::Stale);
        }
        let mut cmd =
            std::process::Command::new(format!("/proc/self/fd/{}", self.file.as_raw_fd()));
        cmd.arg0(TOOL)
            .current_dir("/")
            .env_clear()
            .env("LC_ALL", "C")
            .env("HOME", "/dev/null")
            .env("XDG_CACHE_HOME", "/dev/null")
            .env("XDG_CONFIG_HOME", "/dev/null")
            .env("XDG_DATA_HOME", "/dev/null")
            .env("XDG_STATE_HOME", "/dev/null")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .args(["--noconfig", "--syslog=never", "--terse"]);
        // SAFETY: only Linux syscalls with integer arguments, executed in the
        // child before exec. Do not leak application descriptors, promote
        // privileges or call application code after fork.
        unsafe {
            cmd.pre_exec(|| {
                if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
                    || libc::syscall(
                        libc::SYS_close_range,
                        3u32,
                        u32::MAX,
                        libc::CLOSE_RANGE_CLOEXEC,
                    ) != 0
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut cmd = Command::from(cmd);
        cmd.kill_on_drop(true).reap_on_drop(true);
        Ok(cmd)
    }
    fn selected(&self, target: &Target) -> Result<Command> {
        let mut cmd = self.command()?;
        cmd.args([
            "--disable-usb",
            "--disable-udf",
            "--disable-displays-cache",
            "--disable-dynamic-sleep",
            "--disable-try-get-edid-from-sysfs",
            "--enable-cross-instance-locks",
            "--maxtries=1,3,3",
            "--max-setvcp-and-verify-tries=1",
            "--verify",
            "--bus",
            &target.bus.to_string(),
            "--edid",
            &lawn_toolkit::base::strings::to_hex(&target.edid[..128]),
        ]);
        // A combined selector in 3.0.2 otherwise probes ALL buses. Exclude
        // its entire uint8 namespace except ours, including currently absent
        // buses; the helper filters before I²C detection. Never use detect,
        // display ordinal, force or a bus-only fallback.
        cmd.args(exclusions(target.bus));
        Ok(cmd)
    }
    pub(super) async fn read(&self, target: &Target) -> Result<(u16, u16)> {
        let mut cmd = self.selected(target)?;
        cmd.args(["getvcp", "10"]);
        reading(&execute(cmd, false).await?)
    }
    pub(super) async fn write(&self, target: &Target, raw: u16) -> Result<()> {
        let mut cmd = self.selected(target)?;
        cmd.args(["setvcp", "10", &raw.to_string()]);
        execute(cmd, true).await.map(|_| ())
    }
}

fn exclusions(selected: u8) -> impl Iterator<Item = String> {
    (0..=u8::MAX)
        .filter(move |&n| n != selected)
        .map(|n| format!("--ignore-bus={n}"))
}

async fn execute(mut cmd: Command, write: bool) -> Result<Vec<u8>> {
    let mut child = cmd.spawn().map_err(|_| E::Unavailable)?;
    let mut out = child
        .stdout
        .take()
        .ok_or(if write {
            E::Unconfirmed
        } else {
            E::Unavailable
        })?
        .take(MAX_OUTPUT + 1);
    let uncertain = if write {
        E::Unconfirmed
    } else {
        E::Unavailable
    };
    future::or(
        async {
            let (bytes, status) = future::try_zip(
                async {
                    let mut bytes = Vec::new();
                    out.read_to_end(&mut bytes).await.map_err(|_| uncertain)?;
                    if bytes.len() as u64 > MAX_OUTPUT {
                        return Err(uncertain);
                    }
                    Ok(bytes)
                },
                async { child.status().await.map_err(|_| uncertain) },
            )
            .await?;
            if status.success() {
                Ok(bytes)
            } else {
                Err(uncertain)
            }
        },
        async {
            async_io::Timer::after(TIMEOUT).await;
            Err(if write { E::Unconfirmed } else { E::Deadline })
        },
    )
    .await
}

fn reading(bytes: &[u8]) -> Result<(u16, u16)> {
    let line = std::str::from_utf8(bytes).map_err(|_| E::Malformed)?;
    let fields: Vec<_> = line
        .strip_suffix('\n')
        .unwrap_or(line)
        .split_ascii_whitespace()
        .collect();
    if line.trim_end_matches('\n').contains(['\r', '\n'])
        || fields.len() != 5
        || fields[0..3] != ["VCP", "10", "C"]
    {
        return Err(E::Malformed);
    }
    let number = |v: &str| {
        v.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| v.parse::<u16>().ok())
            .flatten()
            .ok_or(E::Malformed)
    };
    let (current, maximum) = (number(fields[3])?, number(fields[4])?);
    if maximum == 0 || current > maximum {
        return Err(E::Malformed);
    }
    Ok((current, maximum))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excludes_every_other_bus_including_absent_or_newly_hotplugged() {
        for selected in [0, 7, 254] {
            let flags: std::collections::HashSet<_> = exclusions(selected).collect();
            assert_eq!(flags.len(), 255);
            for n in 0..=u8::MAX {
                assert_eq!(flags.contains(&format!("--ignore-bus={n}")), selected != n);
            }
        }
    }
    #[test]
    fn only_one_standard_continuous_luminance_reading() {
        assert_eq!(reading(b"VCP 10 C 50 200\n"), Ok((50, 200)));
        assert_eq!(reading(b"VCP 10 C 0 65535"), Ok((0, 65535)));
        for bad in [
            "VCP 12 C 5 10",
            "VCP 10 SNC x20",
            "VCP 10 C -1 30",
            "VCP 10 C 0 0",
            "VCP 10 C 101 100",
            "VCP 10 C 5 65536",
            "VCP 10 C 80 100\nVCP 10 C 80 100",
            "warning\nVCP 10 C 30 100",
        ] {
            assert!(reading(bad.as_bytes()).is_err(), "{bad}");
        }
    }
}

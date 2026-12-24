// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! Non-privileged client of the administrator-authorized shared folder service.
//! This module never performs privileged filesystem operations itself.
use lawn_toolkit::base::{
    dbus::{Bus, Connection, Proxy},
    dbus_types::DynamicType,
    logging::{LogCategory, LogLevel},
};
use std::{
    ffi::{CString, OsStr},
    fmt, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::Duration,
};
pub const SERVICE: &str = "org.cutefish.ApplicationsFolder";
pub const PATH: &str = "/org/cutefish/ApplicationsFolder";
pub const INTERFACE: &str = SERVICE;
#[derive(Clone)]
enum Transport {
    System,
    Explicit(Option<Connection>),
}
#[derive(Clone)]
pub struct ApplicationsFolder {
    folder: PathBuf,
    transport: Transport,
}
#[derive(Debug)]
pub struct HelperError {
    pub code: i32,
    pub subject: PathBuf,
    pub message: String,
}
impl HelperError {
    fn new(code: i32, subject: &Path, message: String) -> Self {
        Self {
            code,
            subject: subject.into(),
            message,
        }
    }
    pub fn into_io(self) -> io::Error {
        if !self.message.is_empty() && self.code != libc::ECANCELED {
            LogCategory::default_category().log(LogLevel::Warning, |s| {
                s.append(&self);
            });
        }
        io::Error::from_raw_os_error(self.code)
    }
}
impl fmt::Display for HelperError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}",
            self.subject.display(),
            if self.message.is_empty() {
                io::Error::from_raw_os_error(self.code).to_string()
            } else {
                self.message.clone()
            }
        )
    }
}
impl std::error::Error for HelperError {}
impl Default for ApplicationsFolder {
    fn default() -> Self {
        Self {
            folder: "/Applications".into(),
            transport: Transport::System,
        }
    }
}
impl ApplicationsFolder {
    /// Inject a private bus for tests. None represents an unavailable service,
    /// not permission to fall back to the system bus.
    pub fn with_connection(folder: PathBuf, bus: Option<Connection>) -> Self {
        Self {
            folder,
            transport: Transport::Explicit(bus),
        }
    }
    pub fn folder(&self) -> &Path {
        &self.folder
    }
    pub fn needs_helper(&self, parent: &Path) -> bool {
        if parent.canonicalize().ok().as_deref() != Some(&self.folder) {
            return false;
        }
        let Ok(path) = CString::new(self.folder.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: path is an owned NUL-terminated C string for the duration of the call.
        (unsafe { libc::access(path.as_ptr(), libc::W_OK) }) != 0
            && io::Error::last_os_error().raw_os_error() == Some(libc::EACCES)
    }
    /// Ask the operation owner once. Rejection must precede any D-Bus call.
    pub fn authorize(
        &self,
        authorized: &mut bool,
        prompt: Option<&dyn Fn(&Path) -> bool>,
    ) -> io::Result<()> {
        if *authorized {
            return Ok(());
        }
        if prompt.is_some_and(|f| !f(&self.folder)) {
            return Err(io::Error::from_raw_os_error(libc::ECANCELED));
        }
        *authorized = true;
        Ok(())
    }
    fn call<
        B: serde::Serialize + DynamicType,
        R: for<'a> lawn_toolkit::base::dbus_types::DynamicDeserialize<'a>,
    >(
        &self,
        method: &str,
        subject: &Path,
        args: &B,
    ) -> Result<R, HelperError> {
        let bus = match &self.transport {
            Transport::System => async_io::block_on(Connection::open(Bus::System)).ok(),
            Transport::Explicit(b) => b.clone(),
        };
        let Some(bus) = bus else {
            return Err(HelperError::new(libc::EACCES, subject, String::new()));
        };
        let mut p = Proxy::new(Some(bus), SERVICE, PATH, INTERFACE);
        // The helper itself performs administrator authorization; its original
        // D-Bus message did not request the generic interactive-auth flag.
        p.set_timeout(Duration::from_secs(600));
        p.call_blocking(method, args).map_err(|e| {
            if e.name == "org.freedesktop.DBus.Error.AccessDenied" {
                HelperError::new(libc::ECANCELED, subject, String::new())
            } else {
                HelperError::new(libc::EACCES, subject, e.message)
            }
        })
    }
    fn path_answer(r: Result<String, HelperError>, subject: &Path) -> Result<PathBuf, HelperError> {
        let value = r?;
        if value.is_empty() {
            return Err(HelperError::new(libc::EACCES, subject, String::new()));
        }
        Ok(value.into())
    }
    fn text<'a>(value: &'a OsStr, subject: &Path) -> Result<&'a str, HelperError> {
        value
            .to_str()
            .ok_or_else(|| HelperError::new(libc::EILSEQ, subject, String::new()))
    }
    pub fn prepare(&self) -> Result<PathBuf, HelperError> {
        Self::path_answer(self.call("prepare", &self.folder, &()), &self.folder)
    }
    pub fn publish(
        &self,
        staging: &Path,
        name: &OsStr,
        replace: bool,
    ) -> Result<PathBuf, HelperError> {
        let subject = self.folder.join(name);
        Self::path_answer(
            self.call(
                "publish",
                &subject,
                &(
                    Self::text(staging.as_os_str(), &subject)?,
                    Self::text(name, &subject)?,
                    replace,
                ),
            ),
            &subject,
        )
    }
    pub fn release(&self, name: &OsStr) -> Result<PathBuf, HelperError> {
        let subject = self.folder.join(name);
        Self::path_answer(
            self.call("release", &subject, &(Self::text(name, &subject)?,)),
            &subject,
        )
    }
    pub fn discard(&self, staging: &Path) -> Result<(), HelperError> {
        self.call(
            "discard",
            staging,
            &(Self::text(staging.as_os_str(), staging)?,),
        )
    }
}

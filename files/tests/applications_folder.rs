// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

#[path = "volume_support/mod.rs"]
mod support;
use lawn_files::applications_folder::ApplicationsFolder;
use std::{
    cell::Cell,
    ffi::OsStr,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use support::peer::ServiceBus as Bus;
const SERVICE: &str = "org.cutefish.ApplicationsFolder";
const PATH: &str = "/org/cutefish/ApplicationsFolder";
struct Helper(Arc<Mutex<Vec<String>>>);
#[zbus::interface(name = "org.cutefish.ApplicationsFolder")]
impl Helper {
    #[zbus(name = "prepare")]
    fn prepare(&self) -> &str {
        self.0.lock().unwrap().push("prepare".into());
        "/fixture/Applications/staging"
    }
    #[zbus(name = "publish")]
    fn publish(&self, staging: &str, name: &str, replace: bool) -> zbus::fdo::Result<String> {
        self.0
            .lock()
            .unwrap()
            .push(format!("publish:{staging}:{name}:{replace}"));
        match name {
            "deny" => Err(zbus::fdo::Error::AccessDenied("denied".into())),
            "failure" => Err(zbus::fdo::Error::Failed("remote detail".into())),
            "empty" => Ok(String::new()),
            _ => Ok(format!("/fixture/Applications/{name}")),
        }
    }
    #[zbus(name = "release")]
    fn release(&self, name: &str) -> String {
        self.0.lock().unwrap().push(format!("release:{name}"));
        "/fixture/Applications/staging".into()
    }
    #[zbus(name = "discard")]
    fn discard(&self, staging: &str) {
        self.0.lock().unwrap().push(format!("discard:{staging}"))
    }
}
#[test]
fn administrator_folder_asks_before_the_helper() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap().join("Shared");
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let bus = Bus::new();
    let log = Arc::new(Mutex::new(Vec::new()));
    let _svc = bus.serve(PATH, SERVICE, Helper(log.clone()));
    let helper = ApplicationsFolder::with_connection(folder.clone(), Some(bus.connect()));
    // Permission checks use the effective environment. Root can write despite
    // mode bits, so an unprivileged runner is required for this assertion.
    if unsafe { libc::geteuid() } != 0 {
        assert!(helper.needs_helper(&folder));
    }
    assert!(!helper.needs_helper(dir.path()));
    let requested = Cell::new(0);
    let mut authorized = false;
    let reject = |p: &Path| {
        assert_eq!(p, folder);
        requested.set(requested.get() + 1);
        false
    };
    assert_eq!(
        helper
            .authorize(&mut authorized, Some(&reject))
            .unwrap_err()
            .raw_os_error(),
        Some(libc::ECANCELED)
    );
    assert!(!authorized);
    assert_eq!(requested.get(), 1);
    assert!(log.lock().unwrap().is_empty());
    assert!(!folder.join("source").exists());
    let allow = |p: &Path| {
        assert_eq!(p, folder);
        requested.set(requested.get() + 1);
        true
    };
    helper.authorize(&mut authorized, Some(&allow)).unwrap();
    helper.authorize(&mut authorized, Some(&allow)).unwrap();
    assert!(authorized);
    assert_eq!(requested.get(), 2);
    assert!(log.lock().unwrap().is_empty());
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
}
#[test]
fn helper_wire_contract_and_failure_mapping() {
    let bus = Bus::new();
    let log = Arc::new(Mutex::new(Vec::new()));
    let _svc = bus.serve(PATH, SERVICE, Helper(log.clone()));
    let helper =
        ApplicationsFolder::with_connection("/fixture/Applications".into(), Some(bus.connect()));
    let stage = helper.prepare().unwrap();
    assert_eq!(stage, Path::new("/fixture/Applications/staging"));
    assert_eq!(
        helper.publish(&stage, OsStr::new("example"), true).unwrap(),
        Path::new("/fixture/Applications/example")
    );
    assert_eq!(helper.release(OsStr::new("example")).unwrap(), stage);
    helper.discard(&stage).unwrap();
    assert_eq!(
        *log.lock().unwrap(),
        [
            "prepare",
            "publish:/fixture/Applications/staging:example:true",
            "release:example",
            "discard:/fixture/Applications/staging"
        ]
    );
    assert_eq!(
        helper
            .publish(&stage, OsStr::new("deny"), false)
            .unwrap_err()
            .code,
        libc::ECANCELED
    );
    let e = helper
        .publish(&stage, OsStr::new("failure"), false)
        .unwrap_err();
    assert_eq!(e.code, libc::EACCES);
    assert_eq!(e.message, "remote detail");
    assert_eq!(e.subject, PathBuf::from("/fixture/Applications/failure"));
    assert_eq!(
        helper
            .publish(&stage, OsStr::new("empty"), false)
            .unwrap_err()
            .code,
        libc::EACCES
    );
    assert_eq!(
        ApplicationsFolder::with_connection("/fixture".into(), None)
            .prepare()
            .unwrap_err()
            .code,
        libc::EACCES
    );
}

// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

mod enrollment;
mod reader;
pub use enrollment::*;
use lawn_toolkit::base::dbus::{Connection, Error, Proxy};
pub use reader::*;
pub const SERVICE: &str = "net.reactivated.Fprint";
pub const DEVICE_INTERFACE: &str = "net.reactivated.Fprint.Device";
pub const MANAGER_PATH: &str = "/net/reactivated/Fprint/Manager";
pub const MANAGER_INTERFACE: &str = "net.reactivated.Fprint.Manager";
#[derive(Debug, Clone, Copy, Ord, PartialOrd, PartialEq, Eq)]
pub enum Finger {
    LeftThumb,
    LeftIndex,
    LeftMiddle,
    LeftRing,
    LeftLittle,
    RightThumb,
    RightIndex,
    RightMiddle,
    RightRing,
    RightLittle,
}
pub const FINGERS: [Finger; 10] = [
    Finger::LeftThumb,
    Finger::LeftIndex,
    Finger::LeftMiddle,
    Finger::LeftRing,
    Finger::LeftLittle,
    Finger::RightThumb,
    Finger::RightIndex,
    Finger::RightMiddle,
    Finger::RightRing,
    Finger::RightLittle,
];
const NAMES: [&str; 10] = [
    "left-thumb",
    "left-index-finger",
    "left-middle-finger",
    "left-ring-finger",
    "left-little-finger",
    "right-thumb",
    "right-index-finger",
    "right-middle-finger",
    "right-ring-finger",
    "right-little-finger",
];
pub fn finger_name(f: Finger) -> &'static str {
    NAMES[f as usize]
}
pub fn finger_from_name(s: &str) -> Option<Finger> {
    NAMES.iter().position(|n| *n == s).map(|i| FINGERS[i])
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    None,
    NotAuthorized,
    InUse,
    Duplicate,
    Full,
    Disconnected,
    Failed,
}
fn failure(e: &Error) -> Failure {
    if e.name.ends_with(".PermissionDenied") {
        Failure::NotAuthorized
    } else if e.name.ends_with(".AlreadyInUse") {
        Failure::InUse
    } else {
        Failure::Failed
    }
}
fn device(bus: Option<Connection>, path: &str) -> Proxy {
    let mut p = Proxy::new(bus, SERVICE, path, DEVICE_INTERFACE);
    p.set_interactive_authorization_allowed(true);
    p.set_timeout(std::time::Duration::from_secs(120));
    p
}
fn release(bus: &Connection, proxy: Proxy, enrolling: bool) {
    // This short cleanup task deliberately outlives the model. Release can only
    // be sent after EnrollStop replies (including a refused stop).
    bus.native()
        .executor()
        .spawn(
            async move {
                if enrolling {
                    let _: Result<(), _> = proxy.call("EnrollStop", &()).await;
                }
                let _ = proxy.send("Release", &()).await;
            },
            "lawn-fprint-release",
        )
        .detach()
}

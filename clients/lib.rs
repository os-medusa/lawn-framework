//! Headless desktop clients. Construct them on the caller's Lawn EventLoop.
pub mod accounts;
pub mod appearance;
pub mod audio;
pub mod bluez;
#[cfg(target_os = "linux")]
pub mod brightness;
mod delivery;
pub mod display;
pub mod fprint;
pub mod networkmanager;
pub mod packagekit;
pub mod powerprofiles;
pub mod timedate;
pub mod upower;

#[cfg(test)]
#[path = "tests/support/mod.rs"]
pub(crate) mod test_support;

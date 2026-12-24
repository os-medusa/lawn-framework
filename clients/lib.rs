// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! Headless desktop clients. Construct them on the caller's Lawn EventLoop.
pub mod accounts;
pub mod appearance;
pub mod audio;
pub mod bluez;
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

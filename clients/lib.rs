// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Framework-specific service clients. Generic D-Bus/event-loop code belongs in Lawn Toolkit.
pub mod accounts;
pub mod appearance;
pub mod audio;
pub mod bluez;
mod delivery;
pub mod display;
pub mod fprint;
pub mod packagekit;
pub mod powerprofiles;
pub mod timedate;
pub mod upower;

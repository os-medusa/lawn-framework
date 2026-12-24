// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

mod battery_status;
mod device;
pub use battery_status::BatteryStatus;
pub use device::{Device, HistorySample, HistoryType, integer_value};
pub const SERVICE: &str = "org.freedesktop.UPower";
pub const PATH: &str = "/org/freedesktop/UPower";
pub const DISPLAY_DEVICE: &str = "/org/freedesktop/UPower/devices/DisplayDevice";

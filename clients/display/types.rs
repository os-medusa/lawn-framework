// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
// SPDX-License-Identifier: BSD-3-Clause
// Adapted from cutefish-framework/clients/display/display_types.h.
// Chromium upstream: ash/display/cros_display_config.h @ 7acd40ddefff49c9d36144999aafdbb674dbd07a
use serde::{Deserialize, Serialize};
use zvariant::Type;

// These bit positions are the compositor's DisplayCapability wire values.
pub const SCALE: u32 = 1 << 0;
pub const ROTATION: u32 = 1 << 1;
pub const SOFTWARE_MIRROR: u32 = 1 << 2;
pub const COLOR_TRANSFORM: u32 = 1 << 7;
pub type MirrorGroups = Vec<Vec<String>>;
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Mode {
    pub width: i32,
    pub height: i32,
    pub refresh_milli_hz: i32,
    pub pixel_clock_khz: i32,
    pub horizontal_total: i32,
    pub vertical_total: i32,
    pub flags: u32,
    pub preferred: bool,
    pub current: bool,
    pub name: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct RequestedMode {
    pub width: i32,
    pub height: i32,
    pub refresh_milli_hz: i32,
    pub pixel_clock_khz: i32,
    pub horizontal_total: i32,
    pub vertical_total: i32,
    pub flags: u32,
    pub preferred: bool,
    pub name: String,
}
impl From<&Mode> for RequestedMode {
    fn from(m: &Mode) -> Self {
        Self {
            width: m.width,
            height: m.height,
            refresh_milli_hz: m.refresh_milli_hz,
            pixel_clock_khz: m.pixel_clock_khz,
            horizontal_total: m.horizontal_total,
            vertical_total: m.vertical_total,
            flags: m.flags,
            preferred: m.preferred,
            name: m.name.clone(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PhysicalDisplay {
    pub session_id: String,
    pub persistent_key: String,
    pub port_key: String,
    pub edid_key: String,
    pub connector_name: String,
    pub device_path: String,
    pub base_connector_key: String,
    pub path_topology: Vec<String>,
    pub make: String,
    pub model: String,
    pub physical_width_mm: i32,
    pub physical_height_mm: i32,
    pub connection_type: u32,
    pub capabilities: u32,
    pub recommended_scale120: u32,
    pub modes: Vec<Mode>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LogicalDisplay {
    pub id: String,
    pub wayland_name: String,
    pub destinations: Vec<String>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_width: i32,
    pub work_height: i32,
    pub scale120: u32,
    pub rotation: u32,
    pub primary: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct DisplayRequest {
    pub id: String,
    pub enabled: bool,
    pub mode: RequestedMode,
    pub scale120: u32,
    pub rotation: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Placement {
    pub display_id: String,
    pub parent_id: String,
    pub edge: u32,
    pub offset: i32,
}
/// GetState's multiple top-level D-Bus return arguments, not a boxed variant.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct State {
    pub instance_id: String,
    pub seat_id: String,
    pub topology_generation: u64,
    pub applied_revision: u64,
    pub physical: Vec<PhysicalDisplay>,
    pub logical: Vec<LogicalDisplay>,
    pub placements: Vec<Placement>,
    pub preview_token: String,
    pub preview_deadline_ms: u64,
}
impl State {
    pub fn available(&self) -> bool {
        !self.instance_id.is_empty()
    }
    pub fn night_light_available(&self) -> bool {
        self.physical
            .iter()
            .any(|o| o.capabilities & COLOR_TRANSFORM != 0)
    }
    pub fn confirmation_seconds(&self, now_epoch_ms: u64) -> u64 {
        if self.preview_token.is_empty() {
            0
        } else {
            self.preview_deadline_ms
                .saturating_sub(now_epoch_ms)
                .div_ceil(1000)
        }
    }
}
/// Raw error code is retained even if a newer compositor introduces another code.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Operation {
    pub token: String,
    pub succeeded: bool,
    pub degraded: bool,
    pub error_code: u32,
    pub message: String,
    pub affected: Vec<String>,
    pub generation: u64,
    pub revision: u64,
}
impl Operation {
    pub fn visible_in(&self, state: &State) -> bool {
        self.generation == 0
            || (state.topology_generation, state.applied_revision)
                >= (self.generation, self.revision)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_versioned_signatures() {
        assert_eq!(
            (SCALE, ROTATION, SOFTWARE_MIRROR, COLOR_TRANSFORM),
            (1, 2, 4, 128)
        );
        assert_eq!(Mode::SIGNATURE.to_string(), "(iiiiiiubbs)");
        assert_eq!(RequestedMode::SIGNATURE.to_string(), "(iiiiiiubs)");
        assert_eq!(
            PhysicalDisplay::SIGNATURE.to_string(),
            "(sssssssasssiiuuua(iiiiiiubbs))"
        );
        assert_eq!(LogicalDisplay::SIGNATURE.to_string(), "(ssasiiiiiiiiuub)");
        assert_eq!(Placement::SIGNATURE.to_string(), "(ssui)");
        assert_eq!(Operation::SIGNATURE.to_string(), "(sbbusastt)");
    }
    #[test]
    fn completion_generation_and_countdown() {
        let mut s = State {
            topology_generation: 2,
            applied_revision: 10,
            preview_deadline_ms: 3000,
            ..Default::default()
        };
        let op = Operation {
            generation: 2,
            revision: 11,
            ..Default::default()
        };
        assert!(!op.visible_in(&s));
        s.topology_generation = 3;
        s.applied_revision = 1;
        assert!(op.visible_in(&s));
        assert_eq!(s.confirmation_seconds(1999), 0);
        s.preview_token = "a".into();
        assert_eq!(s.confirmation_seconds(1999), 2);
        assert_eq!(s.confirmation_seconds(3000), 0);
    }
}

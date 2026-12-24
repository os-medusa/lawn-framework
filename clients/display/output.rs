// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
// Upstream: chromium/src/ash/display/cros_display_config.cc
// Revision: 7acd40ddefff49c9d36144999aafdbb674dbd07a
// SPDX-License-Identifier: BSD-3-Clause
//! Editable rows, separate from the authoritative compositor snapshot.
use super::{DisplayRequest, MirrorGroups, Mode, PhysicalDisplay, Placement, State};
use std::collections::{BTreeSet, HashSet};
#[derive(Clone, Debug)]
pub struct Output {
    pub physical: PhysicalDisplay,
    pub enabled: bool,
    pub primary: bool,
    pub position: (i32, i32),
    pub scale120: u32,
    pub rotation: u32,
    pub mode_index: usize,
    pub mirror_source: String,
}
impl Output {
    pub fn id(&self) -> &str {
        &self.physical.session_id
    }
    pub fn scale(&self) -> f64 {
        self.scale120 as f64 / 120.
    }
    pub fn recommended_scale(&self) -> f64 {
        self.physical.recommended_scale120 as f64 / 120.
    }
    pub fn resolution_index(&self) -> Option<usize> {
        let mode = self.selected_mode()?;
        self.resolutions()
            .iter()
            .position(|&s| s == (mode.width, mode.height))
    }
    pub fn refresh_rate_index(&self) -> Option<usize> {
        self.refresh_modes()
            .iter()
            .position(|&i| i == self.mode_index)
    }
    /// The sysfs connector basename, never a guessed card number.
    pub fn drm_connector(&self) -> Option<String> {
        if self.physical.connector_name.is_empty() {
            return None;
        }
        let path = std::fs::canonicalize(&self.physical.device_path).ok()?;
        if path.parent() != Some(std::path::Path::new("/dev/dri")) {
            return None;
        }
        let card = path.file_name()?.to_str()?;
        if !card.starts_with("card") {
            return None;
        }
        Some(format!("{card}-{}", self.physical.connector_name))
    }
    pub fn selected_mode(&self) -> Option<&Mode> {
        self.physical.modes.get(self.mode_index)
    }
    pub fn resolutions(&self) -> Vec<(i32, i32)> {
        let mut seen = HashSet::new();
        let mut sizes: Vec<_> = self
            .physical
            .modes
            .iter()
            .map(|m| (m.width, m.height))
            .filter(|s| seen.insert(*s))
            .collect();
        sizes.sort_by_key(|&(w, h)| std::cmp::Reverse(i64::from(w) * i64::from(h)));
        sizes
    }
    pub fn recommended_resolution_index(&self) -> Option<usize> {
        self.resolutions().iter().position(|&(w, h)| {
            self.physical
                .modes
                .iter()
                .any(|m| m.preferred && (m.width, m.height) == (w, h))
        })
    }
    pub fn refresh_modes(&self) -> Vec<usize> {
        let Some(cur) = self.selected_mode() else {
            return vec![];
        };
        let mut modes: Vec<_> = self
            .physical
            .modes
            .iter()
            .enumerate()
            .filter(|(_, m)| (m.width, m.height) == (cur.width, cur.height))
            .map(|(i, _)| i)
            .collect();
        modes.sort_by_key(|&i| self.physical.modes[i].refresh_milli_hz);
        modes
    }
    fn dimensions(&self) -> (i64, i64) {
        let Some(m) = self.selected_mode() else {
            return (1, 1);
        };
        let (w, h) = if self.rotation % 2 == 1 {
            (m.height, m.width)
        } else {
            (m.width, m.height)
        };
        let s = i64::from(self.scale120.max(1));
        (
            (i64::from(w.max(1)) * 120 + s - 1) / s,
            (i64::from(h.max(1)) * 120 + s - 1) / s,
        )
    }
}
pub const SUPPORTED_SCALES: [f64; 8] = [1., 1.25, 1.5, 1.75, 2., 2.5, 3., 4.];
#[derive(Debug, Default)]
pub struct OutputModel {
    rows: Vec<Output>,
    applied: State,
    dirty: bool,
    layout_dirty: bool,
}
impl OutputModel {
    pub fn name(&self, row: usize) -> Option<String> {
        let base = |p: &PhysicalDisplay| {
            if p.connection_type == 1 {
                lawn_framework_common::tr("Built-in Display")
            } else if p.model.is_empty() {
                p.connector_name.clone()
            } else {
                p.model.clone()
            }
        };
        let r = self.rows.get(row)?;
        let p = &r.physical;
        let name = base(p);
        if !p.connector_name.is_empty()
            && p.connector_name != name
            && self
                .rows
                .iter()
                .any(|other| other.id() != r.id() && base(&other.physical) == name)
        {
            Some(
                lawn_framework_common::tr("{name} ({connector})")
                    .replace("{name}", &name)
                    .replace("{connector}", &p.connector_name),
            )
        } else {
            Some(name)
        }
    }
    pub fn rows(&self) -> &[Output] {
        &self.rows
    }
    pub fn dirty(&self) -> bool {
        self.dirty
    }
    pub fn set_state(&mut self, state: &State) {
        let connected: BTreeSet<_> = state
            .physical
            .iter()
            .map(|o| o.session_id.as_str())
            .collect();
        self.rows.retain(|r| connected.contains(r.id()));
        for p in &state.physical {
            let idx = if let Some(i) = self.rows.iter().position(|r| r.id() == p.session_id) {
                i
            } else {
                self.rows.push(Output {
                    physical: p.clone(),
                    enabled: false,
                    primary: false,
                    position: (0, 0),
                    scale120: 120,
                    rotation: 0,
                    mode_index: 0,
                    mirror_source: String::new(),
                });
                self.rows.len() - 1
            };
            let r = &mut self.rows[idx];
            r.physical = p.clone();
            r.enabled = false;
            r.primary = false;
            r.mirror_source.clear();
            if let Some(i) = p.modes.iter().position(|m| m.current) {
                r.mode_index = i
            }
            if let Some(l) = state
                .logical
                .iter()
                .find(|l| l.destinations.contains(&p.session_id))
            {
                r.enabled = true;
                r.primary = l.primary && l.destinations.first() == Some(&p.session_id);
                r.position = (l.x, l.y);
                r.scale120 = l.scale120;
                r.rotation = l.rotation;
                if let Some(src) = l.destinations.first().filter(|s| *s != &p.session_id) {
                    r.mirror_source = src.clone()
                }
            }
        }
        self.applied = state.clone();
        self.dirty = false;
        self.layout_dirty = false;
    }
    pub fn discard(&mut self) {
        self.set_state(&self.applied.clone())
    }
    fn changed(&mut self, layout: bool) -> bool {
        self.dirty = true;
        self.layout_dirty |= layout;
        true
    }
    pub fn set_enabled(&mut self, row: usize, enabled: bool) -> bool {
        let Some(r) = self.rows.get(row) else {
            return false;
        };
        if r.enabled == enabled || (!enabled && self.rows.iter().filter(|r| r.enabled).count() <= 1)
        {
            return false;
        }
        let id = r.id().to_owned();
        let primary = r.primary;
        self.rows[row].enabled = enabled;
        if !enabled {
            for r in &mut self.rows {
                if r.mirror_source == id {
                    r.mirror_source.clear()
                }
            }
            if primary {
                self.rows[row].primary = false;
                if let Some(r) = self
                    .rows
                    .iter_mut()
                    .find(|r| r.enabled && r.mirror_source.is_empty())
                {
                    r.primary = true
                }
            }
        }
        self.changed(true)
    }
    pub fn set_primary(&mut self, row: usize) -> bool {
        if !self.rows.get(row).is_some_and(|r| r.enabled && !r.primary) {
            return false;
        }
        for (i, r) in self.rows.iter_mut().enumerate() {
            r.primary = i == row
        }
        self.changed(false)
    }
    pub fn set_position(&mut self, row: usize, pos: (i32, i32)) -> bool {
        let Some(r) = self.rows.get_mut(row) else {
            return false;
        };
        if r.position == pos {
            return false;
        }
        r.position = pos;
        self.changed(true)
    }
    /// Compositor rotation, in counterclockwise quarter-turns (0 through 3).
    pub fn set_rotation(&mut self, row: usize, v: u32) -> bool {
        let Some(r) = self.rows.get_mut(row) else {
            return false;
        };
        if v > 3 || r.rotation == v {
            return false;
        }
        r.rotation = v;
        self.changed(false)
    }
    pub fn set_scale(&mut self, row: usize, v: f64) -> bool {
        let Some(r) = self.rows.get_mut(row) else {
            return false;
        };
        let s = (v * 120.).round();
        if !(120.0..=480.).contains(&s) || r.scale120 == s as u32 {
            return false;
        }
        r.scale120 = s as u32;
        self.changed(false)
    }
    pub fn set_resolution(&mut self, row: usize, index: usize) -> bool {
        let Some(r) = self.rows.get_mut(row) else {
            return false;
        };
        let Some(&size) = r.resolutions().get(index) else {
            return false;
        };
        let hz = r.selected_mode().map_or(0, |m| m.refresh_milli_hz);
        let Some((i, _)) = r
            .physical
            .modes
            .iter()
            .enumerate()
            .filter(|(_, m)| (m.width, m.height) == size)
            .min_by_key(|(_, m)| m.refresh_milli_hz.abs_diff(hz))
        else {
            return false;
        };
        if r.mode_index == i {
            return false;
        }
        r.mode_index = i;
        self.changed(false)
    }
    pub fn set_refresh_rate(&mut self, row: usize, index: usize) -> bool {
        let Some(r) = self.rows.get_mut(row) else {
            return false;
        };
        let Some(&i) = r.refresh_modes().get(index) else {
            return false;
        };
        if r.mode_index == i {
            return false;
        }
        r.mode_index = i;
        self.changed(false)
    }
    pub fn set_mirror_source(&mut self, row: usize, source: Option<usize>) -> bool {
        let Some(r) = self.rows.get(row) else {
            return false;
        };
        let source_id = if let Some(idx) = source {
            let Some(s) = self.rows.get(idx) else {
                return false;
            };
            if idx == row {
                return false;
            }
            s.id().to_owned()
        } else {
            String::new()
        };
        if r.mirror_source == source_id {
            return false;
        }
        let id = r.id().to_owned();
        let primary = r.primary;
        self.rows[row].mirror_source = source_id.clone();
        if !source_id.is_empty() {
            for r in &mut self.rows {
                if r.mirror_source == id {
                    r.mirror_source = if r.id() == source_id {
                        String::new()
                    } else {
                        source_id.clone()
                    }
                }
            }
            if primary
                && let Some(s) = self
                    .rows
                    .iter_mut()
                    .find(|r| r.id() == source_id && r.enabled && r.mirror_source.is_empty())
            {
                s.primary = true;
                self.rows[row].primary = false
            }
        }
        self.changed(true)
    }
    pub fn primary(&self) -> &str {
        self.rows.iter().find(|r| r.primary).map_or("", Output::id)
    }
    pub fn needs_confirmation(&self) -> bool {
        self.rows.iter().any(|r| {
            r.enabled
                && r.selected_mode().is_some_and(|m| !m.current)
                && r.physical.modes.iter().any(|m| m.current)
        })
    }
    pub fn requests(&self) -> Vec<DisplayRequest> {
        self.rows
            .iter()
            .filter_map(|r| {
                Some(DisplayRequest {
                    id: r.id().into(),
                    enabled: r.enabled,
                    mode: r.selected_mode()?.into(),
                    scale120: r.scale120,
                    rotation: r.rotation,
                })
            })
            .collect()
    }
    pub fn mirror_groups(&self) -> MirrorGroups {
        let mut groups: MirrorGroups = vec![];
        for r in self
            .rows
            .iter()
            .filter(|r| r.enabled && !r.mirror_source.is_empty())
        {
            if let Some(g) = groups.iter_mut().find(|g| g[0] == r.mirror_source) {
                g.push(r.id().into())
            } else {
                groups.push(vec![r.mirror_source.clone(), r.id().into()])
            }
        }
        groups
    }
    /// Pick the nearest non-overlapping edge; preserve the compositor's exact earlier
    /// placements when only scale, refresh, or another non-layout field was edited.
    pub fn placements(&self) -> Vec<Placement> {
        if !self.layout_dirty {
            return self.applied.placements.clone();
        }
        let Some(root) = self.rows.iter().find(|r| r.primary) else {
            return vec![];
        };
        let (w, h) = root.dimensions();
        let mut resolved = vec![(
            root.id(),
            i64::from(root.position.0),
            i64::from(root.position.1),
            w,
            h,
        )];
        let mut out = vec![];
        for r in self
            .rows
            .iter()
            .filter(|r| r.enabled && !r.primary && r.mirror_source.is_empty())
        {
            let (w, h) = r.dimensions();
            let mut best: Option<(i64, &str, u32, i64, i64, i64)> = None;
            for &(parent, px, py, pw, ph) in &resolved {
                let (dx, dy) = (i64::from(r.position.0) - px, i64::from(r.position.1) - py);
                for edge in 0..4 {
                    let horizontal = edge % 2 == 1;
                    let (extent, pe, cross, normal) = match edge {
                        0 => (w, pw, dx, -h),
                        1 => (h, ph, dy, pw),
                        2 => (w, pw, dx, ph),
                        _ => (h, ph, dy, -w),
                    };
                    let overlap = 32.min(extent).min(pe);
                    let offset = cross.clamp(-extent + overlap, pe - overlap);
                    let (cx, cy) = if horizontal {
                        (px + normal, py + offset)
                    } else {
                        (px + offset, py + normal)
                    };
                    if resolved.iter().any(|&(_, x, y, ww, hh)| {
                        cx < x + ww && x < cx + w && cy < y + hh && y < cy + h
                    }) {
                        continue;
                    }
                    let dist = ((if horizontal { dx } else { dy }) - normal).abs()
                        + (cross - offset).abs();
                    if best.as_ref().is_none_or(|(d, ..)| dist < *d) {
                        best = Some((dist, parent, edge, offset, cx, cy));
                    }
                }
            }
            if let Some((_, parent, edge, offset, cx, cy)) = best {
                out.push(Placement {
                    display_id: r.id().into(),
                    parent_id: parent.into(),
                    edge,
                    offset: offset.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                });
                resolved.push((r.id(), cx, cy, w, h));
            }
        }
        out
    }
}
/// Historical selector values. The compositor's wire rotation is a quarter-turn index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Rotation {
    None = 1,
    Left = 2,
    Inverted = 4,
    Right = 8,
}
impl TryFrom<u32> for Rotation {
    type Error = ();
    fn try_from(n: u32) -> Result<Self, ()> {
        match n {
            1 => Ok(Self::None),
            2 => Ok(Self::Left),
            4 => Ok(Self::Inverted),
            8 => Ok(Self::Right),
            _ => Err(()),
        }
    }
}
impl Output {
    pub fn orientation(&self) -> Option<Rotation> {
        match self.rotation {
            0 => Some(Rotation::None),
            1 => Some(Rotation::Left),
            2 => Some(Rotation::Inverted),
            3 => Some(Rotation::Right),
            _ => None,
        }
    }
    pub fn resolution_labels(&self) -> Vec<String> {
        self.resolutions()
            .iter()
            .map(|(w, h)| {
                lawn_toolkit::base::i18n::format(
                    &lawn_framework_common::tr("{width} × {height}"),
                    &[("width", &w.to_string()), ("height", &h.to_string())],
                )
            })
            .collect()
    }
    pub fn refresh_labels(&self) -> Vec<String> {
        self.refresh_modes()
            .into_iter()
            .map(|i| {
                lawn_toolkit::base::i18n::format(
                    &lawn_framework_common::tr("{rate} Hz"),
                    &[(
                        "rate",
                        &format!(
                            "{:.2}",
                            self.physical.modes[i].refresh_milli_hz as f64 / 1000.
                        ),
                    )],
                )
            })
            .collect()
    }
}
impl OutputModel {
    pub fn set_orientation(&mut self, row: usize, v: Rotation) -> bool {
        self.set_rotation(row, (v as u32).trailing_zeros())
    }
    pub fn replication_sources(&self, row: usize) -> Vec<String> {
        std::iter::once(lawn_framework_common::tr("Extend"))
            .chain(
                (0..self.rows.len())
                    .filter(|&i| i != row && row < self.rows.len())
                    .filter_map(|i| self.name(i)),
            )
            .collect()
    }
}

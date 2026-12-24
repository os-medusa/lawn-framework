// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Remember scan results removed by age, not by a fresh scan or a radio toggle.
use super::{ACCESS_POINT, OwnedObjectPath, Snapshot, VariantMap, WIRELESS, get};
use std::collections::{BTreeMap, HashSet};
#[derive(Clone)]
struct Entry {
    device: OwnedObjectPath,
    properties: VariantMap,
    last_scan: i64,
    misses: u8,
    remembered: bool,
}
#[derive(Default)]
pub struct History {
    owner: String,
    entries: BTreeMap<String, Entry>,
}
impl History {
    pub fn owner(&self) -> &str {
        &self.owner
    }
    pub fn update(&mut self, s: &Snapshot, boot_ms: i64) {
        if self.owner != s.owner {
            self.entries.clear();
            self.owner.clone_from(&s.owner)
        }
        let mut listed = HashSet::new();
        for d in s.devices().into_iter().filter(|d| s.device_type(d) == 2) {
            let scan = get::<i64>(s.property(d.as_str(), WIRELESS, "LastScan")).unwrap_or(-1);
            for a in s.access_points(&d) {
                if let Some(props) = s.properties(a.as_str(), ACCESS_POINT) {
                    listed.insert(a.to_string());
                    self.entries.insert(
                        a.to_string(),
                        Entry {
                            device: d.clone(),
                            properties: props.clone(),
                            last_scan: scan,
                            misses: 0,
                            remembered: false,
                        },
                    );
                }
            }
        }
        self.entries.retain(|p, e| {
            if listed.contains(p) {
                return true;
            }
            if get::<bool>(s.manager("WirelessEnabled")) != Some(true)
                || s.device_state(&e.device) < 30
                || s.properties(e.device.as_str(), WIRELESS).is_none()
                || get::<u32>(s.property(e.device.as_str(), WIRELESS, "Mode")) == Some(3)
            {
                return false;
            }
            let scan =
                get::<i64>(s.property(e.device.as_str(), WIRELESS, "LastScan")).unwrap_or(-1);
            if !e.remembered {
                let last_seen = get::<i32>(e.properties.get("LastSeen"))
                    .map(i64::from)
                    .unwrap_or(-1);
                if last_seen < 0
                    || scan < 0
                    || last_seen * 1000 < scan.saturating_sub(5000)
                    || boot_ms.saturating_sub(scan) < 60000
                {
                    return false;
                }
                e.remembered = true;
                e.last_scan = scan;
            } else if scan != e.last_scan {
                e.last_scan = scan;
                e.misses = e.misses.saturating_add(1);
            }
            e.misses < 2 && Self::listed(s, &e.device, &e.properties).is_none()
        });
    }
    pub fn remembered(
        &self,
        device: &OwnedObjectPath,
    ) -> impl Iterator<Item = (&str, &VariantMap)> {
        self.entries
            .iter()
            .filter(move |(_, e)| e.remembered && &e.device == device)
            .map(|(p, e)| (p.as_str(), &e.properties))
    }
    pub fn properties(&self, path: &str) -> Option<&VariantMap> {
        self.entries.get(path).map(|e| &e.properties)
    }
    pub fn listed(
        s: &Snapshot,
        device: &OwnedObjectPath,
        props: &VariantMap,
    ) -> Option<OwnedObjectPath> {
        let ssid = get::<Vec<u8>>(props.get("Ssid")).unwrap_or_default();
        let mac = get::<String>(props.get("HwAddress")).unwrap_or_default();
        let mut best = None;
        let mut strength = -1;
        for ap in s.access_points(device) {
            let Some(other) = s.properties(ap.as_str(), ACCESS_POINT) else {
                continue;
            };
            if !mac.is_empty()
                && get::<String>(other.get("HwAddress"))
                    .is_some_and(|m| m.eq_ignore_ascii_case(&mac))
            {
                return Some(ap);
            }
            let current = i16::from(get::<u8>(other.get("Strength")).unwrap_or(0));
            if current > strength
                && !ssid.is_empty()
                && get::<Vec<u8>>(other.get("Ssid")).as_deref() == Some(&ssid)
                && ["Mode", "Flags", "WpaFlags", "RsnFlags"].iter().all(|key| {
                    get::<u32>(other.get(*key)).unwrap_or(0)
                        == get::<u32>(props.get(*key)).unwrap_or(0)
                })
            {
                best = Some(ap);
                strength = current;
            }
        }
        best
    }
}
pub(super) fn boot_ms() -> i64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the kernel initializes a writable timespec on success.
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) } == 0 {
        t.tv_sec.saturating_mul(1000) + t.tv_nsec / 1_000_000
    } else {
        -1
    }
}

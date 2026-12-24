// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Stable rows computed from NetworkManager snapshots; no process-wide model.
use super::{
    ACTIVE, DEVICE, OwnedObjectPath, Settings, Snapshot, VPN_ACTIVE, WIRELESS, get, paths,
    vpn::Plugins,
    wifi::{self, Security},
};
use std::{
    cmp::{Ordering, Reverse},
    collections::{BTreeMap, HashMap},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Wireless,
    Wired,
    Vpn,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub key: String,
    pub kind: Type,
    pub name: String,
    pub unique_name: String,
    pub ssid: Vec<u8>,
    pub uuid: String,
    pub device: String,
    pub interface: String,
    pub connection: String,
    pub access_point: String,
    pub timestamp: u64,
    pub signal: u8,
    pub security: Security,
    pub wifi_standard: wifi::Standard,
    pub active_state: u32,
    pub icon: String,
    pub can_activate: bool,
    pub status_message: String,
    pub vpn_kind: String,
    pub vpn_uses_user_name: bool,
    pub vpn_user_name: String,
    pub details: Details,
    pub device_state: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub ipv4_address: String,
    pub ipv6_address: String,
    pub gateway: String,
    pub name_server: String,
    pub mac_address: String,
}
fn details(s: &Snapshot, r: &Row) -> Details {
    let mut out = Details::default();
    if r.active_state != 2 {
        return out;
    }
    let active = OwnedObjectPath::try_from(r.connection.as_str())
        .ok()
        .and_then(|p| s.active_for_profile(&p));
    let (object, iface) = if r.kind == Type::Vpn {
        (active.as_ref().map_or("/", |p| p.as_str()), ACTIVE)
    } else {
        (r.device.as_str(), DEVICE)
    };
    for family in [4, 6] {
        let Some(path) =
            get::<OwnedObjectPath>(s.property(object, iface, &format!("Ip{family}Config")))
        else {
            continue;
        };
        let iface = format!("org.freedesktop.NetworkManager.IP{family}Config");
        let prop = |k: &str| s.property(path.as_str(), &iface, k);
        let addresses = get::<Vec<super::ip::Dict>>(prop("AddressData"))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| get::<String>(e.get("address")))
            .collect::<Vec<_>>();
        if family == 4 {
            out.ipv4_address = addresses.first().cloned().unwrap_or_default();
        } else {
            out.ipv6_address = addresses
                .iter()
                .find(|v| {
                    !v.parse::<std::net::Ipv6Addr>()
                        .is_ok_and(|v| v.is_unicast_link_local())
                })
                .or_else(|| addresses.first())
                .cloned()
                .unwrap_or_default();
        }
        if out.gateway.is_empty() {
            out.gateway = get(prop("Gateway")).unwrap_or_default();
        }
        if out.name_server.is_empty() {
            out.name_server = get::<Vec<super::ip::Dict>>(prop("NameserverData"))
                .and_then(|v| v.first().and_then(|e| get(e.get("address"))))
                .unwrap_or_default();
            if out.name_server.is_empty() {
                out.name_server = if family == 4 {
                    get::<Vec<u32>>(prop("Nameservers")).and_then(|v| {
                        v.first()
                            .map(|a| std::net::Ipv4Addr::from(a.to_ne_bytes()).to_string())
                    })
                } else {
                    get::<Vec<Vec<u8>>>(prop("Nameservers")).and_then(|v| {
                        v.first()
                            .and_then(|a| <[u8; 16]>::try_from(a.as_slice()).ok())
                            .map(|a| std::net::Ipv6Addr::from(a).to_string())
                    })
                }
                .unwrap_or_default();
            }
        }
    }
    out.mac_address = get(s.property(&r.device, DEVICE, "HwAddress")).unwrap_or_default();
    out
}
impl Row {
    fn new(kind: Type) -> Self {
        Self {
            key: String::new(),
            kind,
            name: String::new(),
            unique_name: String::new(),
            ssid: Vec::new(),
            uuid: String::new(),
            device: String::new(),
            interface: String::new(),
            connection: String::new(),
            access_point: String::new(),
            timestamp: 0,
            signal: 0,
            security: Security::None,
            wifi_standard: wifi::Standard::Unknown,
            active_state: 4,
            icon: String::new(),
            can_activate: true,
            status_message: String::new(),
            vpn_kind: String::new(),
            vpn_uses_user_name: false,
            vpn_user_name: String::new(),
            details: Default::default(),
            device_state: 0,
        }
    }
}
fn pf<T: TryFrom<super::Variant>>(s: &Settings, g: &str, k: &str) -> Option<T> {
    get(s.get(g)?.get(k))
}
fn profile_ok(s: &Settings) -> bool {
    ["master", "controller"]
        .iter()
        .all(|k| pf::<String>(s, "connection", k).is_none_or(|s| s.is_empty()))
}
fn attach(row: &mut Row, p: &OwnedObjectPath, s: &Settings) {
    row.uuid = pf(s, "connection", "uuid").unwrap_or_default();
    row.name = pf(s, "connection", "id").unwrap_or_default();
    row.timestamp = pf(s, "connection", "timestamp").unwrap_or_default();
    row.connection = p.to_string();
}
fn class(s: Security) -> u8 {
    match s {
        Security::StaticWep | Security::DynamicWep | Security::Leap => 1,
        Security::WpaPsk | Security::Wpa2Psk | Security::Sae => 2,
        s if s.enterprise() => 3,
        _ => 0,
    }
}
fn profile_class(s: &Settings) -> u8 {
    if !s.contains_key("802-11-wireless-security") {
        return 0;
    }
    match pf::<String>(s, "802-11-wireless-security", "key-mgmt").as_deref() {
        Some("none" | "ieee8021x") => 1,
        Some("wpa-eap" | "wpa-eap-suite-b-192") => 3,
        Some("owe") => 0,
        _ => 2,
    }
}
#[derive(Default)]
pub struct Model {
    history: super::ap_history::History,
    rows: Vec<Row>,
    owner: String,
    failures: HashMap<String, String>,
    standards: BTreeMap<String, BTreeMap<String, wifi::Standard>>,
}
impl Model {
    /// Clear rows and owner-scoped history immediately on Monitor.changed with no snapshot.
    pub fn clear(&mut self) {
        self.rows.clear();
        self.failures.clear();
        self.history = Default::default();
        self.owner.clear();
        self.standards.clear();
    }

    /// Feed a read-only nl80211 dump for this interface (or a caller-owned fixture).
    pub fn set_standards(
        &mut self,
        interface: String,
        standards: BTreeMap<String, wifi::Standard>,
    ) {
        self.standards.insert(interface, standards);
    }
    pub fn history(&self) -> &super::ap_history::History {
        &self.history
    }
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    /// Names use the caller's collator (Lawn Locale::compare); VPN order ignores state.
    pub fn list(&self, t: Type, cmp: impl Fn(&str, &str) -> Ordering) -> Vec<&Row> {
        let mut r: Vec<_> = self.rows.iter().filter(|r| r.kind == t).collect();
        let rank = |r: &Row| {
            (
                r.active_state == 2,
                Reverse(r.active_state),
                !r.uuid.is_empty(),
                r.timestamp,
                wifi::strength_step(i32::from(r.signal)),
            )
        };
        r.sort_by(|a, b| {
            (if t == Type::Vpn {
                Ordering::Equal
            } else {
                rank(b).cmp(&rank(a))
            })
            .then_with(|| cmp(&a.name, &b.name))
        });
        r
    }
    pub fn record_active_state(&mut self, s: &Snapshot, active: &str, state: u32, reason: u32) {
        if self.owner != s.owner {
            return;
        }
        if let Some(p) = get::<OwnedObjectPath>(s.property(active, ACTIVE, "Connection")) {
            if state == 1 {
                self.failures.remove(p.as_str());
            } else if state == 4
                && let Some(message) = super::vpn::failure_message(reason)
            {
                self.failures.insert(p.to_string(), message);
            }
        }
    }
    pub fn rebuild(&mut self, s: &Snapshot, locale: &str, plugins: &Plugins) -> bool {
        self.rebuild_at(s, locale, plugins, super::ap_history::boot_ms())
    }
    pub fn rebuild_at(
        &mut self,
        s: &Snapshot,
        locale: &str,
        plugins: &Plugins,
        boot_ms: i64,
    ) -> bool {
        self.history.update(s, boot_ms);
        if self.owner != s.owner {
            self.rows.clear();
            self.failures.clear();
            self.owner.clone_from(&s.owner);
        }
        let mut next = Vec::new();
        for d in s.devices() {
            let path = d.as_str();
            if get::<bool>(s.property(path, DEVICE, "Managed")) != Some(true) {
                continue;
            }
            let active = get::<OwnedObjectPath>(s.property(path, DEVICE, "ActiveConnection"));
            let active = active.as_ref().map_or("/", |p| p.as_str());
            let active_profile = get::<OwnedObjectPath>(s.property(active, ACTIVE, "Connection"));
            let active_state = get::<u32>(s.property(active, ACTIVE, "State")).unwrap_or(4);
            let interface =
                get::<String>(s.property(path, DEVICE, "Interface")).unwrap_or_default();
            let mut profiles = paths(s.property(path, DEVICE, "AvailableConnections"));
            if let Some(p) = &active_profile
                && !profiles.contains(p)
            {
                profiles.push(p.clone())
            }
            match s.device_type(&d) {
                1 => {
                    for p in profiles {
                        let Some(prof) = s.profiles.get(&p).filter(|s| {
                            profile_ok(s)
                                && pf::<String>(s, "connection", "type").as_deref()
                                    == Some("802-3-ethernet")
                        }) else {
                            continue;
                        };
                        let mut r = Row::new(Type::Wired);
                        attach(&mut r, &p, prof);
                        r.device = path.into();
                        r.interface = interface.clone();
                        r.key = format!("{path}|{}", r.uuid);
                        if Some(&p) == active_profile.as_ref() {
                            r.active_state = active_state
                        }
                        r.icon = if r.active_state == 2 {
                            "network-wired-activated"
                        } else {
                            "network-wired"
                        }
                        .into();
                        next.push(r)
                    }
                }
                2 => {
                    let own_mac =
                        get::<String>(s.property(path, DEVICE, "HwAddress")).unwrap_or_default();
                    let caps =
                        get::<u32>(s.property(path, WIRELESS, "WirelessCapabilities")).unwrap_or(0);
                    let active_ap =
                        get::<OwnedObjectPath>(s.property(path, WIRELESS, "ActiveAccessPoint"));
                    let mut rows = Vec::<Row>::new();
                    let listed = s.access_points(&d);
                    let remembered = self
                        .history
                        .remembered(&d)
                        .filter_map(|(p, _)| OwnedObjectPath::try_from(p).ok());
                    for (ap, remembered) in listed
                        .iter()
                        .cloned()
                        .map(|p| (p, false))
                        .chain(remembered.map(|p| (p, true)))
                    {
                        let props =
                            |k: &str| self.history.properties(ap.as_str()).and_then(|v| v.get(k));
                        let id = get::<Vec<u8>>(props("Ssid")).unwrap_or_default();
                        let id = wifi::ssid_key(&id);
                        let rsn = get::<u32>(props("RsnFlags")).unwrap_or(0);
                        if wifi::ssid_hidden(id)
                            || get::<u32>(props("Mode")) != Some(2)
                            || (!own_mac.is_empty()
                                && get::<String>(props("HwAddress"))
                                    .is_some_and(|m| m.eq_ignore_ascii_case(&own_mac)))
                            || rsn & 0x1800 == 0x1800
                        {
                            continue;
                        }
                        let security = wifi::security(
                            caps,
                            get(props("Flags")).unwrap_or(0),
                            get(props("WpaFlags")).unwrap_or(0),
                            rsn,
                            2,
                        );
                        let strength = get::<u8>(props("Strength")).unwrap_or(0);
                        let index = rows
                            .iter()
                            .position(|r| r.ssid == id && class(r.security) == class(security));
                        let is_active = Some(&ap) == active_ap.as_ref();
                        if let Some(i) = index
                            && !is_active
                            && (rows[i].active_state != 4
                                || (remembered
                                    && listed.iter().any(|p| p.as_str() == rows[i].access_point))
                                || rows[i].signal >= strength)
                        {
                            continue;
                        }
                        let mut r = Row::new(Type::Wireless);
                        r.key = format!(
                            "{path}|{}|{}",
                            id.iter().map(|b| format!("{b:02x}")).collect::<String>(),
                            class(security)
                        );
                        r.name = wifi::ssid_label(id, locale);
                        r.ssid = id.to_vec();
                        r.security = security;
                        r.wifi_standard = get::<String>(props("HwAddress"))
                            .and_then(|mac| {
                                self.standards
                                    .get(&interface)?
                                    .get(&mac.to_ascii_lowercase())
                                    .copied()
                            })
                            .unwrap_or(wifi::Standard::Unknown);
                        r.signal = strength;
                        r.device = path.into();
                        r.interface = interface.clone();
                        r.access_point = ap.to_string();
                        r.icon = wifi::strength_icon(i32::from(strength));
                        if is_active {
                            r.active_state = active_state
                        }
                        if let Some(i) = index {
                            rows[i] = r
                        } else {
                            rows.push(r)
                        }
                    }
                    let offered = profiles.clone();
                    let mut later = s
                        .profiles
                        .keys()
                        .filter(|p| !offered.contains(p))
                        .cloned()
                        .collect::<Vec<_>>();
                    later.sort_by(|a, b| a.as_str().cmp(b.as_str()));
                    profiles.extend(later);
                    for p in profiles {
                        let eligible = |r: &Row| {
                            offered.contains(&p)
                                || !listed.iter().any(|a| a.as_str() == r.access_point)
                        };
                        let Some(prof) = s.profiles.get(&p).filter(|s| {
                            profile_ok(s)
                                && (offered.contains(&p)
                                    || (pf::<String>(s, "connection", "interface-name")
                                        .is_none_or(|n| n.is_empty() || n == interface)
                                        && pf::<Vec<u8>>(s, "802-11-wireless", "mac-address")
                                            .is_none_or(|a| {
                                                a.is_empty()
                                                    || a.iter()
                                                        .map(|b| format!("{b:02x}"))
                                                        .collect::<Vec<_>>()
                                                        .join(":")
                                                        .eq_ignore_ascii_case(&own_mac)
                                            })))
                                && pf::<String>(s, "connection", "type").as_deref()
                                    == Some("802-11-wireless")
                                && pf::<String>(s, "802-11-wireless", "mode")
                                    .is_none_or(|m| m.is_empty() || m == "infrastructure")
                        }) else {
                            continue;
                        };
                        let id = pf::<Vec<u8>>(prof, "802-11-wireless", "ssid").unwrap_or_default();
                        let id = wifi::ssid_key(&id);
                        let cl = profile_class(prof);
                        let current = Some(&p) == active_profile.as_ref();
                        let mut at = if current {
                            rows.iter().position(|r| {
                                active_ap
                                    .as_ref()
                                    .is_some_and(|ap| r.access_point == ap.as_str())
                            })
                        } else {
                            None
                        };
                        if at.is_none() {
                            at = rows.iter().position(|r| {
                                eligible(r) && r.ssid == id && class(r.security) == cl
                            })
                        }
                        if at.is_none() {
                            let mut same = rows
                                .iter()
                                .enumerate()
                                .filter(|(_, r)| eligible(r) && r.ssid == id);
                            if let Some((idx, _)) = same.next()
                                && same.next().is_none()
                            {
                                at = Some(idx)
                            }
                        }
                        if at.is_none() && current {
                            let mut r = Row::new(Type::Wireless);
                            r.key = format!("{path}|{p}");
                            r.device = path.into();
                            r.interface = interface.clone();
                            r.ssid = id.to_vec();
                            r.active_state = active_state;
                            r.access_point = active_ap
                                .as_ref()
                                .map(ToString::to_string)
                                .unwrap_or_default();
                            r.security = match cl {
                                1 => Security::StaticWep,
                                2 => Security::Wpa2Psk,
                                3 => Security::Wpa2Eap,
                                _ => Security::None,
                            };
                            r.icon = wifi::strength_icon(0);
                            at = Some(rows.len());
                            rows.push(r)
                        }
                        if let Some(i) = at {
                            let r = &mut rows[i];
                            let timestamp = pf::<u64>(prof, "connection", "timestamp").unwrap_or(0);
                            if !current
                                && !r.connection.is_empty()
                                && (active_profile
                                    .as_ref()
                                    .is_some_and(|p| r.connection == p.as_str())
                                    || r.timestamp >= timestamp)
                            {
                                continue;
                            }
                            attach(r, &p, prof);
                            if current {
                                r.active_state = active_state
                            }
                        }
                    }
                    next.extend(rows)
                }
                _ => {}
            }
        }
        let mut profiles = s.profiles.iter().collect::<Vec<_>>();
        profiles.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
        for (p, prof) in profiles {
            let ty = pf::<String>(prof, "connection", "type").unwrap_or_default();
            if !matches!(ty.as_str(), "vpn" | "wireguard") || !profile_ok(prof) {
                continue;
            }
            let mut r = Row::new(Type::Vpn);
            attach(&mut r, p, prof);
            r.key = format!("vpn|{}", r.uuid);
            r.icon = "network-vpn".into();
            let service = pf::<String>(prof, "vpn", "service-type").unwrap_or_default();
            let kind = if ty == "wireguard" {
                "wireguard"
            } else {
                plugins.short_name(&service)
            };
            r.vpn_kind = super::vpn::kind_label(kind).into();
            let data: super::schema::Values = pf::<HashMap<String, String>>(prof, "vpn", "data")
                .unwrap_or_default()
                .into_iter()
                .collect();
            if let Some(key) = plugins.user_name_key(&service, &data) {
                r.vpn_uses_user_name = true;
                r.vpn_user_name = data.get(key).cloned().unwrap_or_default();
            }
            if ty != "wireguard" && !plugins.installed(&service) {
                r.can_activate = false;
                r.status_message = super::translation::format(
                    "Install {package} to use this VPN.",
                    &[("package", &format!("network-manager-{kind}"))],
                );
            } else if kind == "openconnect" {
                r.can_activate = false;
                r.status_message =
                    super::translation::tr("Signing in to OpenConnect VPNs isn't supported yet.")
            } else if let Some(m) = self.failures.get(p.as_str()) {
                r.status_message = m.clone()
            }
            if let Some(a) = s.active_for_profile(p) {
                r.active_state = match get::<u32>(s.property(a.as_str(), VPN_ACTIVE, "VpnState")) {
                    Some(1..=4) => 1,
                    Some(5) => 2,
                    Some(6..) => 4,
                    _ => get(s.property(a.as_str(), ACTIVE, "State")).unwrap_or(4),
                }
            }
            next.push(r)
        }
        let mut counts = BTreeMap::<String, u32>::new();
        for r in &next {
            *counts.entry(r.name.clone()).or_default() += 1
        }
        for r in &mut next {
            r.details = details(s, r);
            r.device_state = OwnedObjectPath::try_from(r.device.as_str())
                .ok()
                .map_or(0, |p| s.device_state(&p));
            r.unique_name = if counts[&r.name] > 1 && !r.interface.is_empty() {
                super::translation::format(
                    "{name} ({device})",
                    &[("name", &r.name), ("device", &r.interface)],
                )
            } else {
                r.name.clone()
            }
        }
        let order: HashMap<_, _> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.key.as_str(), i))
            .collect();
        next.sort_by_key(|r| order.get(r.key.as_str()).copied().unwrap_or(usize::MAX));
        let changed = self.rows != next;
        self.rows = next;
        changed
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::networkmanager::{
        ACCESS_POINT, MANAGER, SERVICE, VariantMap,
        ip::{array, string},
    };
    fn p(s: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(s).unwrap()
    }
    pub(super) fn snapshot() -> Snapshot {
        let mut s = Snapshot {
            objects: Default::default(),
            profiles: Default::default(),
            profile_errors: Default::default(),
            permissions: Ok(Default::default()),
            owner: ":1.4".into(),
        };
        let d = p("/dev/1");
        let a = p("/ap/1");
        let b = p("/ap/2");
        let c = p("/ap/3");
        s.objects.insert(
            p(MANAGER),
            [(
                SERVICE.into(),
                [("Devices".into(), array(vec![d.clone()]))].into(),
            )]
            .into(),
        );
        s.objects.insert(
            d,
            [
                (
                    DEVICE.into(),
                    [
                        ("DeviceType".into(), 2u32.into()),
                        ("Managed".into(), true.into()),
                        ("Interface".into(), string("wlan0")),
                    ]
                    .into(),
                ),
                (
                    WIRELESS.into(),
                    [
                        (
                            "AccessPoints".into(),
                            array(vec![a.clone(), b.clone(), c.clone()]),
                        ),
                        (
                            "ActiveAccessPoint".into(),
                            super::super::Variant::from(
                                lawn_toolkit::base::dbus::zvariant::ObjectPath::try_from("/")
                                    .unwrap(),
                            ),
                        ),
                    ]
                    .into(),
                ),
            ]
            .into(),
        );
        for (ap, id, n) in [(a, "Zoo", 18), (b, "Cafe", 30), (c, "Cafe", 77)] {
            let v = VariantMap::from([
                ("Ssid".into(), array(id.as_bytes().to_vec())),
                ("Mode".into(), 2u32.into()),
                ("Strength".into(), (n as u8).into()),
            ]);
            s.objects.insert(ap, [(ACCESS_POINT.into(), v)].into());
        }
        s
    }
    #[test]
    fn same_ssid_uses_strongest_and_preserves_row_keys() {
        let mut s = snapshot();
        let mut m = Model::default();
        let plugins = Plugins::default();
        assert!(m.rebuild(&s, "en_US", &plugins));
        assert_eq!(m.rows().len(), 2);
        assert_eq!(m.rows()[1].access_point, "/ap/3");
        assert_eq!(m.list(Type::Wireless, str::cmp)[0].name, "Cafe");
        let key = m.rows()[1].key.clone();
        s.objects
            .get_mut(&p("/ap/2"))
            .unwrap()
            .get_mut(ACCESS_POINT)
            .unwrap()
            .insert("Strength".into(), 80u8.into());
        assert!(m.rebuild(&s, "en_US", &plugins));
        assert_eq!(m.rows()[1].access_point, "/ap/2");
        assert_eq!(m.rows()[1].key, key);
        assert!(!m.rebuild(&s, "en_US", &plugins));
    }
    #[test]
    fn aged_ap_survives_until_two_new_scans() {
        let mut s = snapshot();
        let m = s
            .objects
            .get_mut(&p(MANAGER))
            .unwrap()
            .get_mut(SERVICE)
            .unwrap();
        m.insert("WirelessEnabled".into(), true.into());
        let dev = s.objects.get_mut(&p("/dev/1")).unwrap();
        dev.get_mut(DEVICE)
            .unwrap()
            .insert("State".into(), 30u32.into());
        dev.get_mut(WIRELESS)
            .unwrap()
            .insert("LastScan".into(), 10000i64.into());
        let plug = Plugins::default();
        let mut m = Model::default();
        s.objects
            .get_mut(&p("/ap/1"))
            .unwrap()
            .get_mut(ACCESS_POINT)
            .unwrap()
            .insert("LastSeen".into(), 10i32.into());
        m.rebuild_at(&s, "en", &plug, 10000);
        s.objects.remove(&p("/ap/1"));
        s.objects
            .get_mut(&p("/dev/1"))
            .unwrap()
            .get_mut(WIRELESS)
            .unwrap()
            .insert("AccessPoints".into(), array(vec![p("/ap/2"), p("/ap/3")]));
        m.rebuild_at(&s, "en", &plug, 95000);
        assert!(m.rows().iter().any(|r| r.name == "Zoo"));
        for (i, scan) in [100000i64, 110000].into_iter().enumerate() {
            s.objects
                .get_mut(&p("/dev/1"))
                .unwrap()
                .get_mut(WIRELESS)
                .unwrap()
                .insert("LastScan".into(), scan.into());
            m.rebuild_at(&s, "en", &plug, scan);
            assert_eq!(m.rows().iter().any(|r| r.name == "Zoo"), i == 0);
        }
    }
}

#[cfg(test)]
mod detail_tests {
    use super::*;
    use crate::networkmanager::{
        ACCESS_POINT, MANAGER, SERVICE, Variant,
        ip::{Dict, array, string},
    };
    fn path(s: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(s).unwrap()
    }
    fn obj(s: &'static str) -> Variant {
        Variant::from(zbus::zvariant::ObjectPath::try_from(s).unwrap())
    }
    #[test]
    fn unreadable_active_profile_and_hidden_ap_that_gets_named() {
        let mut s = super::tests::snapshot();
        let mut m = Model::default();
        let plugins = Plugins::default();
        let d = s.objects.get_mut(&path("/dev/1")).unwrap();
        d.get_mut(DEVICE)
            .unwrap()
            .insert("ActiveConnection".into(), obj("/active"));
        d.get_mut(DEVICE)
            .unwrap()
            .insert("HwAddress".into(), string("02:00:00:00:00:01"));
        d.get_mut(DEVICE)
            .unwrap()
            .insert("Ip4Config".into(), obj("/ip4"));
        d.get_mut(WIRELESS)
            .unwrap()
            .insert("ActiveAccessPoint".into(), obj("/ap/3"));
        s.objects.insert(
            path("/active"),
            [(
                ACTIVE.into(),
                [
                    ("State".into(), 2u32.into()),
                    ("Connection".into(), obj("/unreadable")),
                ]
                .into(),
            )]
            .into(),
        );
        s.objects.insert(
            path("/ip4"),
            [(
                "org.freedesktop.NetworkManager.IP4Config".into(),
                [
                    (
                        "AddressData".into(),
                        array(vec![Dict::from([("address".into(), string("192.0.2.4"))])]),
                    ),
                    ("Gateway".into(), string("192.0.2.1")),
                    (
                        "Nameservers".into(),
                        array(vec![u32::from_ne_bytes([192, 0, 2, 7])]),
                    ),
                ]
                .into(),
            )]
            .into(),
        );
        s.objects
            .get_mut(&path("/ap/1"))
            .unwrap()
            .get_mut(ACCESS_POINT)
            .unwrap()
            .insert("Ssid".into(), array(Vec::<u8>::new()));
        m.rebuild(&s, "C", &plugins);
        assert_eq!(m.rows().len(), 1);
        let r = &m.rows()[0];
        assert_eq!(r.active_state, 2);
        assert!(r.connection.is_empty());
        assert_eq!(r.details.ipv4_address, "192.0.2.4");
        assert_eq!(r.details.gateway, "192.0.2.1");
        assert_eq!(r.details.name_server, "192.0.2.7");
        assert_eq!(r.details.mac_address, "02:00:00:00:00:01");
        s.objects
            .get_mut(&path("/ap/1"))
            .unwrap()
            .get_mut(ACCESS_POINT)
            .unwrap()
            .insert("Ssid".into(), array(b"Garden".to_vec()));
        m.rebuild(&s, "C", &plugins);
        assert!(m.rows().iter().any(|r| r.name == "Garden"));
    }
    #[test]
    fn vpn_rows_use_plugin_state_and_filter_cancelled_failures() {
        let mut s = super::tests::snapshot();
        let mut m = Model::default();
        let service = "org.freedesktop.NetworkManager.openvpn";
        let plugins = Plugins(vec![super::super::vpn::Plugin {
            name: "openvpn".into(),
            services: vec![service.into()],
        }]);
        s.profiles.insert(
            path("/vpn"),
            [
                (
                    "connection".into(),
                    [
                        ("id".into(), string("Test VPN")),
                        ("type".into(), string("vpn")),
                        ("uuid".into(), string("test")),
                    ]
                    .into(),
                ),
                (
                    "vpn".into(),
                    [
                        ("service-type".into(), string(service)),
                        (
                            "data".into(),
                            HashMap::<String, String>::from([
                                ("connection-type".into(), "password".into()),
                                ("username".into(), "fixture".into()),
                            ])
                            .into(),
                        ),
                    ]
                    .into(),
                ),
            ]
            .into(),
        );
        s.objects
            .get_mut(&path(MANAGER))
            .unwrap()
            .get_mut(SERVICE)
            .unwrap()
            .insert("ActiveConnections".into(), array(vec![path("/active")]));
        s.objects.insert(
            path("/active"),
            [
                (
                    ACTIVE.into(),
                    [
                        ("State".into(), 2u32.into()),
                        ("Connection".into(), obj("/vpn")),
                    ]
                    .into(),
                ),
                (VPN_ACTIVE.into(), [("VpnState".into(), 3u32.into())].into()),
            ]
            .into(),
        );
        m.rebuild(&s, "C", &plugins);
        let r = m.list(Type::Vpn, str::cmp)[0];
        assert_eq!(r.active_state, 1);
        assert!(r.can_activate && r.vpn_uses_user_name);
        assert_eq!(r.vpn_user_name, "fixture");
        s.objects
            .get_mut(&path("/active"))
            .unwrap()
            .get_mut(VPN_ACTIVE)
            .unwrap()
            .insert("VpnState".into(), 5u32.into());
        m.rebuild(&s, "C", &plugins);
        assert_eq!(m.list(Type::Vpn, str::cmp)[0].active_state, 2);
        m.record_active_state(&s, "/active", 4, 9);
        m.record_active_state(&s, "/active", 4, 2);
        m.rebuild(&s, "C", &plugins);
        assert!(m.list(Type::Vpn, str::cmp)[0].status_message.is_empty());
        m.record_active_state(&s, "/active", 4, 10);
        m.rebuild(&s, "C", &plugins);
        assert_eq!(
            m.list(Type::Vpn, str::cmp)[0].status_message,
            super::super::vpn::failure_message(10).unwrap()
        );
        m.rebuild(&s, "C", &Plugins::default());
        assert!(!m.list(Type::Vpn, str::cmp)[0].can_activate);
        assert!(
            m.list(Type::Vpn, str::cmp)[0]
                .status_message
                .contains("network-manager-openvpn")
        );
    }
}

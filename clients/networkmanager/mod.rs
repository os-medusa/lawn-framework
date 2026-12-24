// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! Async NetworkManager calls and read-only snapshots, on Lawn Toolkit's D-Bus connection.
//! All paths belong to the specific daemon owner that produced them.
use lawn_toolkit::base::{
    dbus::{Bus, Connection, Proxy, Reply},
    dbus_types::{OwnedObjectPath, Variant, VariantMap},
};
use std::{collections::BTreeMap, time::Duration};
pub mod schema;
mod translation;
pub const SERVICE: &str = "org.freedesktop.NetworkManager";
pub const ROOT: &str = "/org/freedesktop";
pub const MANAGER: &str = "/org/freedesktop/NetworkManager";
pub const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
pub const SETTINGS_IFACE: &str = "org.freedesktop.NetworkManager.Settings";
pub const CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
pub const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
pub const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
pub const VPN_ACTIVE: &str = "org.freedesktop.NetworkManager.VPN.Connection";
pub const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
pub const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
pub const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
pub type Settings = BTreeMap<String, VariantMap>;
pub type ManagedObjects = std::collections::HashMap<OwnedObjectPath, BTreeMap<String, VariantMap>>;
fn paths(v: Option<&Variant>) -> Vec<OwnedObjectPath> {
    get(v).unwrap_or_default()
}
fn get<T: TryFrom<Variant>>(v: Option<&Variant>) -> Option<T> {
    T::try_from(v?.try_clone().ok()?).ok()
}
#[derive(Clone)]
pub struct Client {
    bus: Connection,
    owner: String,
}
impl Client {
    pub async fn system() -> Reply<Self> {
        Self::new(Connection::open(Bus::System).await?).await
    }
    pub async fn new(bus: Connection) -> Reply<Self> {
        let owner = bus
            .proxy(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
            )
            .call("GetNameOwner", &(SERVICE,))
            .await?;
        Ok(Self { bus, owner })
    }
    pub fn owner(&self) -> &str {
        &self.owner
    }
    fn proxy(&self, path: &str, iface: &str, interactive: bool) -> Proxy {
        let mut p = self.bus.proxy(&self.owner, path, iface);
        if interactive {
            p.set_timeout(Duration::from_secs(120));
            p.set_interactive_authorization_allowed(true)
        }
        p
    }
    pub async fn snapshot(&self) -> Reply<Snapshot> {
        let objects: ManagedObjects = self
            .proxy(ROOT, OBJECT_MANAGER, false)
            .call("GetManagedObjects", &())
            .await?;
        let mut profiles = std::collections::HashMap::new();
        let mut profile_errors = std::collections::HashMap::new();
        for (path, ifaces) in &objects {
            if ifaces.contains_key(CONNECTION) {
                match self.settings(path).await {
                    Ok(s) => {
                        profiles.insert(path.clone(), s);
                    }
                    Err(e) => {
                        profile_errors.insert(path.clone(), e);
                    }
                }
            }
        }
        let permissions = self
            .proxy(MANAGER, SERVICE, false)
            .call("GetPermissions", &())
            .await;
        Ok(Snapshot {
            owner: self.owner.clone(),
            objects,
            profiles,
            profile_errors,
            permissions,
        })
    }
    pub async fn settings(&self, path: &OwnedObjectPath) -> Reply<Settings> {
        self.proxy(path.as_str(), CONNECTION, false)
            .call("GetSettings", &())
            .await
    }
    /// Pass an edited copy of GetSettings, not a reconstructed profile; wire types and unknown keys survive.
    pub async fn update(&self, path: &OwnedObjectPath, profile: &Settings) -> Reply<()> {
        self.proxy(path.as_str(), CONNECTION, true)
            .call("Update", &(profile,))
            .await
    }
    pub async fn add_connection(&self, profile: &Settings) -> Reply<OwnedObjectPath> {
        self.proxy(SETTINGS, SETTINGS_IFACE, true)
            .call("AddConnection", &(profile,))
            .await
    }
    pub async fn remove_connection(&self, path: &OwnedObjectPath) -> Reply<()> {
        self.proxy(path.as_str(), CONNECTION, true)
            .call("Delete", &())
            .await
    }
    pub async fn activate(
        &self,
        profile: &OwnedObjectPath,
        device: &OwnedObjectPath,
        specific: &OwnedObjectPath,
    ) -> Reply<OwnedObjectPath> {
        self.proxy(MANAGER, SERVICE, true)
            .call("ActivateConnection", &(profile, device, specific))
            .await
    }
    pub async fn add_and_activate(
        &self,
        profile: &Settings,
        device: &OwnedObjectPath,
        specific: &OwnedObjectPath,
    ) -> Reply<(OwnedObjectPath, OwnedObjectPath)> {
        self.proxy(MANAGER, SERVICE, true)
            .call("AddAndActivateConnection", &(profile, device, specific))
            .await
    }
    pub async fn deactivate(&self, active: &OwnedObjectPath) -> Reply<()> {
        self.proxy(MANAGER, SERVICE, true)
            .call("DeactivateConnection", &(active,))
            .await
    }
    pub async fn set_wireless_enabled(&self, enabled: bool) -> Reply<()> {
        self.proxy(MANAGER, SERVICE, false)
            .set_property("WirelessEnabled", &enabled.into())
            .await
    }
    pub async fn request_scan(
        &self,
        interface: Option<&str>,
    ) -> Reply<Vec<(OwnedObjectPath, Reply<()>)>> {
        let mut results = Vec::new();
        for path in self.snapshot().await?.scan_devices(interface) {
            let p = self.proxy(path.as_str(), WIRELESS, false);
            results.push((path, p.call("RequestScan", &(VariantMap::new(),)).await))
        }
        Ok(results)
    }
    pub async fn set_wired_enabled(
        &self,
        enabled: bool,
    ) -> Reply<Vec<(OwnedObjectPath, Reply<()>)>> {
        let snapshot = self.snapshot().await?;
        let mut results = Vec::new();
        let any = OwnedObjectPath::try_from("/").expect("static path");
        for d in snapshot
            .devices()
            .into_iter()
            .filter(|d| snapshot.managed_ethernet(d))
        {
            let state = snapshot.device_state(&d);
            let p = self.proxy(d.as_str(), DEVICE, true);
            let reply = if !enabled && (40..=100).contains(&state) {
                p.call("Disconnect", &()).await
            } else if enabled && state == 30 {
                self.activate(&any, &d, &any).await.map(|_| ())
            } else {
                self.proxy(d.as_str(), DEVICE, false)
                    .set_property("Autoconnect", &enabled.into())
                    .await
            };
            results.push((d, reply));
        }
        Ok(results)
    }
}
pub struct Snapshot {
    pub owner: String,
    pub objects: ManagedObjects,
    pub profiles: std::collections::HashMap<OwnedObjectPath, Settings>,
    /// An unreadable profile is not an empty one.
    pub profile_errors: std::collections::HashMap<OwnedObjectPath, lawn_toolkit::base::dbus::Error>,
    pub permissions: Reply<BTreeMap<String, String>>,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct EnabledConnections {
    pub networking: bool,
    pub wireless: bool,
    pub wireless_hardware: bool,
    pub wired_available: bool,
    pub wired_enabled: bool,
}
impl Snapshot {
    pub fn properties(&self, path: &str, iface: &str) -> Option<&VariantMap> {
        self.objects
            .get(&OwnedObjectPath::try_from(path).ok()?)?
            .get(iface)
    }
    pub fn property(&self, path: &str, iface: &str, key: &str) -> Option<&Variant> {
        self.properties(path, iface)?.get(key)
    }
    pub fn manager(&self, key: &str) -> Option<&Variant> {
        self.property(MANAGER, SERVICE, key)
    }
    pub fn devices(&self) -> Vec<OwnedObjectPath> {
        paths(self.manager("Devices"))
    }
    pub fn active_connections(&self) -> Vec<OwnedObjectPath> {
        paths(self.manager("ActiveConnections"))
    }
    pub fn access_points(&self, device: &OwnedObjectPath) -> Vec<OwnedObjectPath> {
        paths(self.property(device.as_str(), WIRELESS, "AccessPoints"))
    }
    pub fn device_state(&self, path: &OwnedObjectPath) -> u32 {
        get::<(u32, u32)>(self.property(path.as_str(), DEVICE, "StateReason"))
            .map(|(s, _)| s)
            .or_else(|| get(self.property(path.as_str(), DEVICE, "State")))
            .unwrap_or(0)
    }
    pub fn device_type(&self, path: &OwnedObjectPath) -> u32 {
        get(self.property(path.as_str(), DEVICE, "DeviceType")).unwrap_or(0)
    }
    fn managed_ethernet(&self, d: &OwnedObjectPath) -> bool {
        self.device_type(d) == 1
            && get::<bool>(self.property(d.as_str(), DEVICE, "Managed")).unwrap_or(false)
    }
    pub fn scan_devices(&self, interface: Option<&str>) -> Vec<OwnedObjectPath> {
        if !get::<bool>(self.manager("WirelessEnabled")).unwrap_or(false) {
            return Vec::new();
        }
        self.devices()
            .into_iter()
            .filter(|d| {
                self.device_type(d) == 2
                    && self.device_state(d) >= 30
                    && get::<u32>(self.property(d.as_str(), WIRELESS, "Mode")) != Some(3)
                    && interface.filter(|s| !s.is_empty()).is_none_or(|name| {
                        get::<String>(self.property(d.as_str(), DEVICE, "Interface")).as_deref()
                            == Some(name)
                    })
            })
            .collect()
    }
    pub fn enabled_connections(&self) -> EnabledConnections {
        let mut e = EnabledConnections {
            networking: get(self.manager("NetworkingEnabled")).unwrap_or(false),
            wireless: get(self.manager("WirelessEnabled")).unwrap_or(false),
            wireless_hardware: get(self.manager("WirelessHardwareEnabled")).unwrap_or(false),
            ..Default::default()
        };
        for d in self
            .devices()
            .into_iter()
            .filter(|d| self.managed_ethernet(d))
        {
            e.wired_available = true;
            e.wired_enabled |= (40..=100).contains(&self.device_state(&d))
                || get(self.property(d.as_str(), DEVICE, "Autoconnect")).unwrap_or(false)
        }
        e
    }
    pub fn shares_new_connections(&self) -> bool {
        self.permissions
            .as_ref()
            .ok()
            .and_then(|m| m.get("org.freedesktop.NetworkManager.settings.modify.system"))
            .is_some_and(|v| v == "yes")
    }
    pub fn hotspot_connection(&self) -> Option<&OwnedObjectPath> {
        self.profiles
            .iter()
            .filter_map(|(path, s)| {
                let mode = get::<String>(s.get("802-11-wireless")?.get("mode"))?;
                let ipv4 = get::<String>(s.get("ipv4")?.get("method"))?;
                (matches!(mode.as_str(), "ap" | "adhoc") && ipv4 == "shared").then_some(path)
            })
            .min_by(|a, b| a.as_str().cmp(b.as_str()))
    }
}
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod original_wire_tests;
#[cfg(test)]
use crate::test_support as support;
#[cfg(test)]
mod tests;
#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod translation_tests;
pub mod vpn;
pub mod vpn_editor;
pub mod vpn_files;
pub mod wifi;
pub mod wifi_scan;

pub mod ip;
pub mod wireguard;

pub mod actions;
pub mod connections;

pub mod monitor;

pub mod model;

pub mod ap_history;

pub mod secret_reader;

pub mod hotspot;
pub mod lifecycle;

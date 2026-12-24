// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Typed desktop operations. "Shared" is an explicit policy decision, not the default.
use super::{
    ACTIVE, Client, DEVICE, OwnedObjectPath, Reply, Settings, Snapshot, VariantMap, WIRELESS, get,
    ip::{self, array, string},
    paths, wifi,
};
use lawn_toolkit::base::{dbus::Error, uuid::Uuid};
pub enum Scope<'a> {
    AllUsers,
    User(&'a str),
}
impl Scope<'_> {
    pub(super) fn apply(&self, map: &mut VariantMap) -> Result<u32, String> {
        match self {
            Self::AllUsers => Ok(0),
            Self::User(name) if !name.is_empty() && !name.contains([':', '\0']) => {
                map.insert("permissions".into(), array(vec![format!("user:{name}:")]));
                Ok(1)
            }
            _ => Err("A private profile needs a valid user name.".into()),
        }
    }
}
pub enum Login<'a> {
    Personal(&'a str),
    Enterprise {
        username: &'a str,
        password: &'a str,
    },
}
fn eap(username: &str, password: &str, flags: u32) -> VariantMap {
    [
        ("eap".into(), array(vec!["peap".to_string(), "ttls".into()])),
        ("phase2-auth".into(), string("mschapv2")),
        ("identity".into(), string(username)),
        ("password".into(), string(password)),
        ("password-flags".into(), flags.into()),
    ]
    .into()
}
/// Visible networks: leave SSID, mode and key management to NM's AP selection.
pub fn join_profile(
    name: &str,
    ty: wifi::Security,
    login: Login<'_>,
    scope: Scope<'_>,
) -> Result<Settings, String> {
    let mut connection = VariantMap::from([("id".into(), string(name))]);
    let flags = scope.apply(&mut connection)?;
    let mut s = Settings::from([("connection".into(), connection)]);
    match (login, ty) {
        (
            Login::Enterprise { username, password },
            wifi::Security::WpaEap | wifi::Security::Wpa2Eap,
        ) => {
            if username.trim().is_empty() {
                return Err("An enterprise network requires a user name.".into());
            }
            s.insert("802-1x".into(), eap(username, password, flags));
        }
        (Login::Personal(p), ty) if !ty.enterprise() => {
            if ty.needs_password() {
                let mut sec = VariantMap::new();
                if ty == wifi::Security::StaticWep {
                    sec.insert("wep-key-flags".into(), flags.into());
                    if !p.is_empty() {
                        sec.insert("wep-key0".into(), string(p));
                        sec.insert("wep-key-type".into(), 1u32.into());
                    }
                } else {
                    sec.insert("psk-flags".into(), flags.into());
                    if !p.is_empty() {
                        sec.insert("psk".into(), string(p));
                    }
                }
                s.insert("802-11-wireless-security".into(), sec);
            }
        }
        _ => return Err("Sign-in method is incompatible with this network.".into()),
    }
    Ok(s)
}
pub enum HiddenSecurity {
    Open,
    Wep,
    Wpa,
    Wpa2Wpa3,
    Wpa3,
    WpaEap,
    Wpa2Eap,
    Wpa3Eap,
}
pub fn hidden_profile(
    ssid: &str,
    ty: HiddenSecurity,
    username: &str,
    password: &str,
    scope: Scope<'_>,
) -> Result<Settings, String> {
    if ssid.is_empty() || ssid.len() > 32 {
        return Err("SSID must contain 1 to 32 bytes.".into());
    }
    let mut c = VariantMap::from([
        ("id".into(), string(ssid)),
        ("type".into(), string("802-11-wireless")),
        ("uuid".into(), string(&Uuid::generate().to_string())),
    ]);
    let flags = scope.apply(&mut c)?;
    let mut s = Settings::from([
        ("connection".into(), c),
        (
            "802-11-wireless".into(),
            [
                ("ssid".into(), array(ssid.as_bytes().to_vec())),
                ("hidden".into(), true.into()),
                ("mode".into(), string("infrastructure")),
            ]
            .into(),
        ),
        ("ipv4".into(), [("method".into(), string("auto"))].into()),
    ]);
    let sec = match ty {
        HiddenSecurity::Open => return Ok(s),
        HiddenSecurity::Wep => [
            ("key-mgmt".into(), string("none")),
            ("auth-alg".into(), string("open")),
            ("wep-key-type".into(), 1u32.into()),
            ("wep-tx-keyidx".into(), 0u32.into()),
            ("wep-key0".into(), string(password)),
            ("wep-key-flags".into(), flags.into()),
        ]
        .into(),
        HiddenSecurity::Wpa | HiddenSecurity::Wpa2Wpa3 | HiddenSecurity::Wpa3 => {
            let sae = matches!(ty, HiddenSecurity::Wpa3);
            let mut sec = VariantMap::from([
                (
                    "key-mgmt".into(),
                    string(if sae { "sae" } else { "wpa-psk" }),
                ),
                ("psk".into(), string(password)),
                ("psk-flags".into(), flags.into()),
            ]);
            if !sae {
                sec.insert(
                    "proto".into(),
                    array(vec![if matches!(ty, HiddenSecurity::Wpa) {
                        "wpa".to_owned()
                    } else {
                        "rsn".to_owned()
                    }]),
                );
            }
            sec
        }
        _ => {
            s.insert("802-1x".into(), eap(username, password, flags));
            let mut sec = VariantMap::from([
                ("key-mgmt".into(), string("wpa-eap")),
                (
                    "proto".into(),
                    array(vec![if matches!(ty, HiddenSecurity::WpaEap) {
                        "wpa".to_owned()
                    } else {
                        "rsn".to_owned()
                    }]),
                ),
            ]);
            if matches!(ty, HiddenSecurity::Wpa3Eap) {
                sec.insert("pmf".into(), 3i32.into());
            }
            sec
        }
    };
    s.insert("802-11-wireless-security".into(), sec);
    Ok(s)
}
pub fn hotspot_profile(name: &str, password: &str, capabilities: u32) -> Settings {
    let ap = capabilities & 0x40 != 0;
    let mut s = Settings::from([
        (
            "connection".into(),
            [
                ("id".into(), string(name)),
                ("uuid".into(), string(&Uuid::generate().to_string())),
                ("type".into(), string("802-11-wireless")),
                ("autoconnect".into(), false.into()),
            ]
            .into(),
        ),
        (
            "802-11-wireless".into(),
            [
                ("ssid".into(), array(wifi::ssid_bytes(name).to_vec())),
                ("mode".into(), string(if ap { "ap" } else { "adhoc" })),
            ]
            .into(),
        ),
        ("ipv4".into(), [("method".into(), string("shared"))].into()),
        ("ipv6".into(), [("method".into(), string("ignore"))].into()),
    ]);
    if !password.is_empty() {
        let sec = if ap {
            let mut sec = VariantMap::from([
                ("key-mgmt".into(), string("wpa-psk")),
                ("psk".into(), string(password)),
            ]);
            if capabilities & 0x20 != 0 {
                sec.insert("proto".into(), array(vec!["rsn".to_owned()]));
                for k in ["pairwise", "group"] {
                    sec.insert(k.into(), array(vec!["ccmp".to_owned()]));
                }
            }
            sec
        } else {
            [
                ("key-mgmt".into(), string("none")),
                ("wep-key-type".into(), 2u32.into()),
                ("wep-key0".into(), string(password)),
            ]
            .into()
        };
        s.insert("802-11-wireless-security".into(), sec);
    }
    s
}
impl Snapshot {
    pub fn active_for_profile(&self, profile: &OwnedObjectPath) -> Option<OwnedObjectPath> {
        self.active_connections().into_iter().find(|a| {
            get::<OwnedObjectPath>(self.property(a.as_str(), ACTIVE, "Connection")).as_ref()
                == Some(profile)
        })
    }
    pub fn device_for_profile(&self, profile: &OwnedObjectPath) -> Option<OwnedObjectPath> {
        let a = self.active_for_profile(profile)?;
        paths(self.property(a.as_str(), ACTIVE, "Devices"))
            .into_iter()
            .next()
    }
    pub fn current_addresses(&self, profile: &OwnedObjectPath) -> ip::Form {
        let mut f = ip::Form::default();
        let Some(d) = self.device_for_profile(profile) else {
            return f;
        };
        for (n, which) in [(4, &mut f.ipv4), (6, &mut f.ipv6)] {
            let Some(config) =
                get::<OwnedObjectPath>(self.property(d.as_str(), DEVICE, &format!("Ip{n}Config")))
            else {
                continue;
            };
            let iface = format!("org.freedesktop.NetworkManager.IP{n}Config");
            let entries =
                get::<Vec<ip::Dict>>(self.property(config.as_str(), &iface, "AddressData"))
                    .unwrap_or_default();
            for a in &entries {
                let Some(addr) = get::<String>(a.get("address")).and_then(|v| ip::parse_ip(&v))
                else {
                    continue;
                };
                if matches!(addr,std::net::IpAddr::V6(v) if v.is_unicast_link_local()) {
                    continue;
                }
                let p = get::<u32>(a.get("prefix")).unwrap_or(0);
                which.address = addr.to_string();
                which.mask_or_prefix = if n == 4 {
                    if (1..=32).contains(&p) {
                        std::net::Ipv4Addr::from(u32::MAX << (32 - p)).to_string()
                    } else {
                        String::new()
                    }
                } else {
                    p.to_string()
                };
                which.gateway =
                    get(self.property(config.as_str(), &iface, "Gateway")).unwrap_or_default();
                break;
            }
        }
        f
    }
}
impl Client {
    pub async fn add_private_vpn(
        &self,
        mut profile: Settings,
        user: &str,
    ) -> Reply<OwnedObjectPath> {
        let c = profile.entry("connection".into()).or_default();
        Scope::User(user).apply(c).map_err(invalid)?;
        c.insert("autoconnect".into(), false.into());
        self.add_connection(&profile).await
    }
    /// Reapply the saved profile on the active device. As upstream, a device that
    /// cannot reapply the change gets an ActivateConnection for this exact profile.
    pub async fn save_ip(
        &self,
        connection: &OwnedObjectPath,
        form: &ip::Form,
    ) -> Reply<SaveResult> {
        let existing = self.settings(connection).await?;
        let (s, changed) = ip::settings(form, &existing).map_err(invalid)?;
        if !changed {
            return Ok(SaveResult::Unchanged);
        }
        self.update(connection, &s).await?;
        let snap = match self.snapshot().await {
            Ok(s) => s,
            Err(e) => return Ok(SaveResult::Saved { reapply: Err(e) }),
        };
        let reapply = if let Some(d) = snap.device_for_profile(connection) {
            match self
                .proxy(d.as_str(), DEVICE, true)
                .call::<_, ()>("Reapply", &(Settings::new(), 0u64, 0u32))
                .await
            {
                Err(e) if e.name != "org.freedesktop.NetworkManager.Device.NotActive" => {
                    let activation = self
                        .activate(connection, &d, &OwnedObjectPath::try_from("/").unwrap())
                        .await;
                    return Ok(SaveResult::Reactivation {
                        reapply_error: e,
                        activation,
                    });
                }
                r => r,
            }
        } else {
            Ok(())
        };
        Ok(SaveResult::Saved { reapply })
    }
    pub async fn join_hidden(
        &self,
        ssid: &str,
        ty: HiddenSecurity,
        username: &str,
        password: &str,
        scope: Scope<'_>,
    ) -> Reply<OwnedObjectPath> {
        let profile = hidden_profile(ssid, ty, username, password, scope).map_err(invalid)?;
        let s = self.snapshot().await?;
        let Some(d) = s.devices().into_iter().find(|d| {
            s.device_type(d) == 2
                && s.device_state(d) >= 30
                && get::<u32>(s.property(d.as_str(), WIRELESS, "Mode")) != Some(3)
        }) else {
            return self.add_connection(&profile).await;
        };
        let options = VariantMap::from([("ssids".into(), array(vec![ssid.as_bytes().to_vec()]))]);
        let _: Reply<()> = self
            .proxy(d.as_str(), WIRELESS, false)
            .call("RequestScan", &(options,))
            .await;
        self.add_and_activate(&profile, &d, &OwnedObjectPath::try_from("/").unwrap())
            .await
            .map(|(p, _)| p)
    }
}
pub enum SaveResult {
    Unchanged,
    Saved {
        reapply: Reply<()>,
    },
    Reactivation {
        reapply_error: Error,
        activation: Reply<OwnedObjectPath>,
    },
}
fn invalid(s: String) -> Error {
    Error {
        name: "org.freedesktop.DBus.Error.InvalidArgs".into(),
        message: s,
    }
}
impl Client {
    /// Handler-level deletion of a bridge/bond profile and its explicitly linked
    /// port profiles. Low-level remove_connection always targets only one path.
    /// The bus has no transaction covering multiple deletes: stop on failure.
    pub async fn remove_profile(&self, parent: &OwnedObjectPath) -> Reply<()> {
        let read = |s: &Settings, k: &str| get::<String>(s.get("connection")?.get(k));
        let target = self.settings(parent).await?;
        let ty = read(&target, "type").unwrap_or_default();
        if !matches!(ty.as_str(), "bridge" | "bond") {
            return self.remove_connection(parent).await;
        }
        let Some(uuid) = read(&target, "uuid").filter(|v| !v.is_empty()) else {
            return Err(invalid(
                "A controller without a UUID cannot be removed safely.".into(),
            ));
        };
        let snap = self.snapshot().await?;
        if snap
            .profiles
            .iter()
            .any(|(p, s)| p != parent && read(s, "uuid").as_deref() == Some(uuid.as_str()))
        {
            return Err(invalid("The controller UUID is not unique.".into()));
        }
        let port = |s: &Settings| {
            let Some(info) = s.get("connection") else {
                return false;
            };
            let mut linked = false;
            for key in ["controller", "master"] {
                let Some(v) = info.get(key) else {
                    continue;
                };
                let Some(owner) = get::<String>(Some(v)) else {
                    return false;
                };
                if owner.is_empty() {
                    continue;
                }
                if owner != uuid {
                    return false;
                }
                linked = true;
            }
            linked
        };
        let mut ports = snap
            .profiles
            .iter()
            .filter(|(p, s)| *p != parent && port(s))
            .map(|(p, _)| p.clone())
            .collect::<Vec<_>>();
        ports.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        // Recheck readable identities directly before each destructive call; never
        // infer ownership from names, device interfaces, active paths or unreadable settings.
        for child in ports {
            let current = self.settings(parent).await?;
            if read(&current, "uuid").as_deref() != Some(uuid.as_str())
                || read(&current, "type").as_deref() != Some(ty.as_str())
            {
                return Err(invalid(
                    "The controller changed while removing its ports.".into(),
                ));
            }
            if port(&self.settings(&child).await?) {
                self.remove_connection(&child).await?;
            }
        }
        let current = self.settings(parent).await?;
        if read(&current, "uuid").as_deref() != Some(uuid.as_str())
            || read(&current, "type").as_deref() != Some(ty.as_str())
        {
            return Err(invalid(
                "The controller changed while removing its ports.".into(),
            ));
        }
        self.remove_connection(parent).await
    }
}

pub struct WirelessNetwork {
    pub device: OwnedObjectPath,
    pub name: String,
    pub security: wifi::Security,
}
impl Snapshot {
    pub fn wireless_network(&self, ap: &OwnedObjectPath, locale: &str) -> Option<WirelessNetwork> {
        let d = self
            .devices()
            .into_iter()
            .find(|d| self.access_points(d).contains(ap))?;
        let p = self.properties(ap.as_str(), super::ACCESS_POINT)?;
        Some(WirelessNetwork {
            name: wifi::ssid_label(&get::<Vec<u8>>(p.get("Ssid")).unwrap_or_default(), locale),
            security: wifi::security(
                get(self.property(d.as_str(), WIRELESS, "WirelessCapabilities")).unwrap_or(0),
                get(p.get("Flags")).unwrap_or(0),
                get(p.get("WpaFlags")).unwrap_or(0),
                get(p.get("RsnFlags")).unwrap_or(0),
                get(p.get("Mode")).unwrap_or(0),
            ),
            device: d,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_wifi_profile() {
        let s = join_profile(
            "Cafe",
            wifi::Security::Wpa2Psk,
            Login::Personal("fake-only"),
            Scope::User("test"),
        )
        .unwrap();
        assert!(!s.contains_key("802-11-wireless"));
        assert!(!s["802-11-wireless-security"].contains_key("key-mgmt"));
        assert_eq!(
            get::<u32>(s["802-11-wireless-security"].get("psk-flags")),
            Some(1)
        );
        assert_eq!(
            get::<Vec<String>>(s["connection"].get("permissions")).unwrap(),
            ["user:test:"]
        );
    }
    #[test]
    fn enterprise_sign_in_only() {
        let s = join_profile(
            "Lab",
            wifi::Security::Wpa2Eap,
            Login::Enterprise {
                username: "example",
                password: "fixture-only",
            },
            Scope::AllUsers,
        )
        .unwrap();
        assert!(s.contains_key("802-1x"));
        assert!(!s.contains_key("802-11-wireless-security"));
        assert_eq!(
            get::<Vec<String>>(s["802-1x"].get("eap")).unwrap(),
            ["peap", "ttls"]
        );
    }
    #[test]
    fn hidden_network_typed_fields() {
        let s = hidden_profile(
            "Office",
            HiddenSecurity::Wpa3Eap,
            "test",
            "fixture",
            Scope::User("test"),
        )
        .unwrap();
        assert_eq!(
            s["802-11-wireless"]["ssid"].value_signature().to_string(),
            "ay"
        );
        assert_eq!(
            get::<i32>(s["802-11-wireless-security"].get("pmf")),
            Some(3)
        );
        assert!(!s["connection"].contains_key("psk"));
    }
    #[test]
    fn private_hotspot_addressing() {
        let s = hotspot_profile("My hotspot", "fixtureonly", 0x60);
        assert_eq!(get::<bool>(s["connection"].get("autoconnect")), Some(false));
        assert_eq!(
            get::<String>(s["ipv4"].get("method")).as_deref(),
            Some("shared")
        );
        assert_eq!(
            get::<String>(s["802-11-wireless"].get("mode")).as_deref(),
            Some("ap")
        );
    }
}

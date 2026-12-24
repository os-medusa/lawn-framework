// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! User-initiated activation. Object paths and watches always belong to a single daemon owner.
use super::{
    actions::{Login, Scope, hotspot_profile, join_profile},
    ap_history::History,
    *,
};
use futures_lite::{StreamExt, future};
use lawn_toolkit::base::dbus::{Error, MatchRule};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activation {
    Up,
    Failed,
    Removed,
    Indeterminate,
}
impl Activation {
    pub fn hotspot_failure_message(self) -> Option<String> {
        matches!(self,Self::Failed|Self::Removed).then(||super::translation::tr("The hotspot could not be started. The Wi-Fi adapter may not support it on this channel or with this password."))
    }
}
#[derive(Debug)]
pub struct Hotspot {
    pub device: Option<OwnedObjectPath>,
    pub capabilities: u32,
    pub allowed: bool,
    pub replaces: Option<String>,
    pub active: Option<OwnedObjectPath>,
}
fn absent() -> OwnedObjectPath {
    OwnedObjectPath::try_from("/").unwrap()
}
fn refpath(v: Option<&Variant>) -> Option<OwnedObjectPath> {
    get::<OwnedObjectPath>(v).filter(|p| p.as_str() != "/")
}
fn bad(msg: &str) -> Error {
    Error {
        name: "org.freedesktop.DBus.Error.InvalidArgs".into(),
        message: super::translation::tr(msg),
    }
}
impl Snapshot {
    pub fn hotspot(&self) -> Hotspot {
        let mut dev = None;
        let mut best = (false, false);
        let mut capabilities = 0;
        for d in self.devices() {
            if self.device_type(&d) != 2
                || get::<bool>(self.property(d.as_str(), DEVICE, "Managed")) != Some(true)
            {
                continue;
            }
            let caps = get::<u32>(self.property(d.as_str(), WIRELESS, "WirelessCapabilities"))
                .unwrap_or(0);
            if caps & 0xc0 == 0 {
                continue;
            }
            let score = (
                caps & 0x40 != 0,
                refpath(self.property(d.as_str(), DEVICE, "ActiveConnection")).is_none(),
            );
            if dev.is_none() || score > best {
                best = score;
                dev = Some(d);
                capabilities = caps
            }
        }
        let hotspot = self.hotspot_connection();
        let replaces = dev
            .as_ref()
            .and_then(|d| refpath(self.property(d.as_str(), DEVICE, "ActiveConnection")))
            .and_then(|a| {
                (refpath(self.property(a.as_str(), ACTIVE, "Connection")).as_ref() != hotspot)
                    .then(|| get::<String>(self.property(a.as_str(), ACTIVE, "Id")))
                    .flatten()
            });
        let active = hotspot
            .and_then(|p| self.active_for_profile(p))
            .filter(|a| {
                matches!(
                    get(self.property(a.as_str(), ACTIVE, "State")),
                    Some(1u32 | 2)
                )
            });
        Hotspot {
            device: dev,
            capabilities,
            allowed: get::<bool>(self.manager("WirelessEnabled")).unwrap_or(false)
                && self
                    .permissions
                    .as_ref()
                    .ok()
                    .and_then(|p| p.get("org.freedesktop.NetworkManager.wifi.share.protected"))
                    .is_none_or(|v| v != "no"),
            replaces,
            active,
        }
    }
}
pub struct JoinOptions<'a> {
    pub login: Login<'a>,
    pub user: &'a str,
    pub locale: &'a str,
    pub session_agent: Option<&'a Connection>,
}
pub enum Join {
    Prompted,
    Unavailable,
    Started {
        profile: OwnedObjectPath,
        active: OwnedObjectPath,
        state: Activation,
    },
}
impl Client {
    async fn objects(&self) -> Reply<Snapshot> {
        Ok(Snapshot {
            owner: self.owner.clone(),
            objects: self
                .proxy(ROOT, OBJECT_MANAGER, false)
                .call("GetManagedObjects", &())
                .await?,
            profiles: Default::default(),
            profile_errors: Default::default(),
            permissions: Ok(Default::default()),
        })
    }
    /// Subscribe first: NM can remove the active object before its method reply reaches us.
    pub async fn activation(&self, active: &OwnedObjectPath) -> Reply<Activation> {
        let rule = MatchRule {
            sender: self.owner.clone(),
            path: active.to_string(),
            interface: ACTIVE.into(),
            member: "StateChanged".into(),
            ..Default::default()
        };
        let mut state = self.bus.subscribe(&rule).await?;
        let mut remove = self
            .bus
            .subscribe(&MatchRule {
                sender: self.owner.clone(),
                path: ROOT.into(),
                interface: OBJECT_MANAGER.into(),
                member: "InterfacesRemoved".into(),
                ..Default::default()
            })
            .await?;
        let observed = self.objects().await?;
        if observed.properties(active.as_str(), ACTIVE).is_none() {
            return Ok(Activation::Removed);
        }
        match get::<u32>(observed.property(active.as_str(), ACTIVE, "State")) {
            Some(2) => return Ok(Activation::Up),
            Some(3 | 4) => return Ok(Activation::Failed),
            _ => {}
        }
        let until = async {
            loop {
                let msg = future::or(async { state.next().await.map(|v| (true, v)) }, async {
                    remove.next().await.map(|v| (false, v))
                })
                .await;
                let Some((is_state, Ok(m))) = msg else {
                    return Activation::Indeterminate;
                };
                if is_state {
                    match m.body().deserialize::<(u32, u32)>() {
                        Ok((2, _)) => return Activation::Up,
                        Ok((4, _)) => return Activation::Failed,
                        _ => {}
                    }
                } else if m
                    .body()
                    .deserialize::<(OwnedObjectPath, Vec<String>)>()
                    .is_ok_and(|(p, i)| p == *active && i.iter().any(|i| i == ACTIVE))
                {
                    return Activation::Removed;
                }
            }
        };
        Ok(future::or(until, async {
            async_io::Timer::after(Duration::from_secs(120)).await;
            Activation::Indeterminate
        })
        .await)
    }
    pub async fn disconnect_profile(
        &self,
        profile: Option<&OwnedObjectPath>,
        device: Option<&OwnedObjectPath>,
    ) -> Reply<()> {
        let s = self.objects().await?;
        for a in s.active_connections() {
            let ds = paths(s.property(a.as_str(), ACTIVE, "Devices"));
            let on = device.is_some_and(|d| ds.contains(d));
            if profile.is_some_and(|p| {
                refpath(s.property(a.as_str(), ACTIVE, "Connection")).as_ref() != Some(p)
            }) || profile.is_none() && !on
            {
                continue;
            }
            if let Some(d) = device
                && s.device_type(d) == 2
                && !get::<bool>(s.property(a.as_str(), ACTIVE, "Vpn")).unwrap_or(false)
            {
                if on {
                    self.proxy(d.as_str(), DEVICE, true)
                        .call::<_, ()>("Disconnect", &())
                        .await?;
                }
            } else {
                self.deactivate(&a).await?;
            }
        }
        Ok(())
    }
    pub async fn start_hotspot(
        &self,
        name: &str,
        password: &str,
    ) -> Reply<(OwnedObjectPath, Activation)> {
        if name.is_empty()
            || name.len() > 32
            || (!password.is_empty() && !wifi::psk_valid(password))
        {
            return Err(bad("Invalid hotspot name or password."));
        }
        let s = self.snapshot().await?;
        let h = s.hotspot();
        let d = h
            .device
            .ok_or_else(|| bad("No Wi-Fi adapter can run a hotspot."))?;
        if !h.allowed {
            return Err(bad("Wireless sharing is not allowed."));
        }
        let mut form = hotspot_profile(name, password, h.capabilities);
        let any = absent();
        let active = if let Some(existing) = s.hotspot_connection() {
            if let Some(uuid) = s.profiles[existing]
                .get("connection")
                .and_then(|v| v.get("uuid"))
            {
                form.get_mut("connection")
                    .unwrap()
                    .insert("uuid".into(), uuid.clone());
            }
            self.update(existing, &form).await?;
            self.activate(existing, &d, &any).await?
        } else {
            self.add_and_activate(&form, &d, &any).await?.1
        };
        let state = self.activation(&active).await?;
        Ok((active, state))
    }
    pub async fn stop_hotspot(&self) -> Reply<()> {
        if let Some(a) = self.snapshot().await?.hotspot().active {
            self.deactivate(&a).await?
        }
        Ok(())
    }
    /// Join an AP currently in the cache, or rescan for an explicitly chosen remembered AP.
    /// The session agent can be provided for its normal interactive credential prompt.
    pub async fn join(
        &self,
        device: &OwnedObjectPath,
        requested: &OwnedObjectPath,
        history: &History,
        options: JoinOptions<'_>,
    ) -> Reply<Join> {
        let JoinOptions {
            login,
            user,
            locale,
            session_agent,
        } = options;
        let s = self.snapshot().await?;
        let mut ap = requested.clone();
        let mut props = s.properties(ap.as_str(), ACCESS_POINT).cloned();
        if props.is_none() {
            if history.owner() != self.owner() {
                return Ok(Join::Unavailable);
            }
            let Some(remembered) = history
                .remembered(device)
                .find(|(p, _)| *p == requested.as_str())
                .map(|(_, p)| p.clone())
            else {
                return Ok(Join::Unavailable);
            };
            let mut events = self
                .bus
                .subscribe(&MatchRule {
                    sender: self.owner.clone(),
                    path_namespace: ROOT.into(),
                    ..Default::default()
                })
                .await?;
            let _: Reply<()> = self
                .proxy(device.as_str(), WIRELESS, false)
                .call("RequestScan", &(VariantMap::new(),))
                .await;
            let lookup = async {
                let mut hist_scan = get::<i64>(s.property(device.as_str(), WIRELESS, "LastScan"));
                let mut misses = 0;
                loop {
                    let now = self.objects().await?;
                    if let Some(a) = History::listed(&now, device, &remembered) {
                        let p = now.properties(a.as_str(), ACCESS_POINT).cloned();
                        return Ok(Some((a, p)));
                    }
                    if !get::<bool>(now.manager("WirelessEnabled")).unwrap_or(false)
                        || now.device_state(device) < 30
                    {
                        return Ok(None);
                    }
                    let scan = get::<i64>(now.property(device.as_str(), WIRELESS, "LastScan"));
                    if hist_scan != scan {
                        misses += 1;
                        hist_scan = scan;
                        if misses >= 2 {
                            return Ok(None);
                        }
                    }
                    let Some(Ok(_)) = events.next().await else {
                        return Ok(None);
                    };
                }
            };
            let found: Reply<_> = future::or(lookup, async {
                async_io::Timer::after(Duration::from_secs(120)).await;
                Ok(None)
            })
            .await;
            let Some((found, p)) = found? else {
                return Ok(Join::Unavailable);
            };
            ap = found;
            props = p;
        }
        let Some(p) = props else {
            return Ok(Join::Unavailable);
        };
        let ty = wifi::security(
            get(s.property(device.as_str(), WIRELESS, "WirelessCapabilities")).unwrap_or(0),
            get(p.get("Flags")).unwrap_or(0),
            get(p.get("WpaFlags")).unwrap_or(0),
            get(p.get("RsnFlags")).unwrap_or(0),
            get(p.get("Mode")).unwrap_or(0),
        );
        let name = wifi::ssid_label(&get::<Vec<u8>>(p.get("Ssid")).unwrap_or_default(), locale);
        if let Login::Personal("") = login
            && ty.needs_password()
            && let Some(bus) = session_agent
            && bus
                .proxy(
                    "org.cutefish.SecretAgent",
                    "/SecretAgent",
                    "org.cutefish.SecretAgent",
                )
                .call::<_, ()>(
                    "ConnectWireless",
                    &(
                        device.as_str(),
                        ap.as_str(),
                        &name,
                        ty == wifi::Security::StaticWep,
                    ),
                )
                .await
                .is_ok()
        {
            return Ok(Join::Prompted);
        }
        let scope = if s.shares_new_connections() {
            Scope::AllUsers
        } else {
            Scope::User(user)
        };
        let form = join_profile(&name, ty, login, scope).map_err(|e| bad(&e))?;
        let (profile, active) = self.add_and_activate(&form, device, &ap).await?;
        let state = self.activation(&active).await?;
        // Never delete arbitrary profiles, only the one created by this call, and
        // never on timeout or a daemon read error.
        if matches!(state, Activation::Failed | Activation::Removed) {
            self.remove_connection(&profile).await?
        }
        Ok(Join::Started {
            profile,
            active,
            state,
        })
    }
}

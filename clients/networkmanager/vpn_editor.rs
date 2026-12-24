// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Side-effect-free editor forms, explicit form saves, and separately requested secret reads.
use super::{
    actions::Scope,
    ip::{array, string},
    schema::{self, Values},
    vpn::{Plugins, kind_label},
    *,
};
use lawn_toolkit::base::{dbus::Error, uuid::Uuid};
use std::collections::HashMap;
type Strings = HashMap<String, String>;
fn values(v: Option<&Variant>) -> Values {
    get::<Strings>(v).unwrap_or_default().into_iter().collect()
}
fn dictionary(v: Values) -> Variant {
    v.into_iter().collect::<Strings>().into()
}
fn text(s: &Settings, group: &str, field: &str) -> String {
    get(s.get(group).and_then(|g| g.get(field))).unwrap_or_default()
}
fn kind(p: &Plugins, s: &Settings) -> String {
    if text(s, "connection", "type") == "wireguard" {
        "wireguard".into()
    } else {
        p.short_name(&text(s, "vpn", "service-type")).into()
    }
}
fn err(s: impl Into<String>) -> Error {
    Error {
        name: "org.freedesktop.DBus.Error.InvalidArgs".into(),
        message: s.into(),
    }
}
pub struct Form {
    pub kind: String,
    pub name: String,
    pub label: String,
    pub package: String,
    pub installed: bool,
    pub shared: bool,
    pub own_network_only: bool,
    pub exportable: bool,
    pub export_patterns: Vec<&'static str>,
    pub fields: Vec<schema::FormField>,
    pub wireguard: Option<wireguard::Form>,
}
impl Form {
    /// GetSettings is sufficient. No background secret lookups, no passwords in fields.
    pub fn read(plugins: &Plugins, new_kind: &str, existing: Option<&Settings>) -> Self {
        let empty = Settings::new();
        let s = existing.unwrap_or(&empty);
        let k = existing
            .map(|s| kind(plugins, s))
            .unwrap_or_else(|| new_kind.into());
        let wg = k == "wireguard";
        let info = s.get("connection");
        let perms = get::<Vec<String>>(info.and_then(|m| m.get("permissions"))).unwrap_or_default();
        Self {
            label: kind_label(&k).into(),
            package: format!("network-manager-{k}"),
            installed: wg || plugins.installed(&format!("org.freedesktop.NetworkManager.{k}")),
            name: text(s, "connection", "id"),
            shared: existing.is_some() && perms.is_empty(),
            own_network_only: ["ipv4", "ipv6"]
                .iter()
                .any(|g| get::<bool>(s.get(*g).and_then(|m| m.get("never-default"))) == Some(true)),
            exportable: wg || schema::exportable(&k),
            export_patterns: if wg {
                vec!["*.conf"]
            } else {
                schema::import_patterns(&k).to_vec()
            },
            fields: if wg {
                Vec::new()
            } else {
                schema::form_fields(&k, &values(s.get("vpn").and_then(|m| m.get("data"))))
            },
            wireguard: wg.then(|| wireguard::form(s)),
            kind: k,
        }
    }
}
#[derive(Default)]
pub struct Edit {
    pub kind: String,
    pub name: String,
    pub shared: bool,
    pub own_network_only: bool,
    pub values: Values,
    pub storage: BTreeMap<String, u32>,
    pub secrets: Values,
    pub wireguard: wireguard::Form,
}
impl Edit {
    pub fn settings(
        &self,
        existing: Option<&Settings>,
        plugins: &Plugins,
        user: &str,
    ) -> Result<Settings, String> {
        let adding = existing.is_none();
        let mut s = existing.cloned().unwrap_or_default();
        let k = if adding {
            self.kind.clone()
        } else {
            kind(plugins, &s)
        };
        if k == "wireguard" {
            let mut f = self.wireguard.clone();
            f.name = self.name.clone();
            s = wireguard::settings(&f, &s)?;
        } else {
            let (data, secrets) = schema::apply(
                &k,
                &self.values,
                &self
                    .storage
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            match (self.shared, *v) {
                                (true, 1) => 0,
                                (false, 0) => 1,
                                (_, v) => v,
                            },
                        )
                    })
                    .collect(),
                &self.secrets,
                self.shared,
                &values(s.get("vpn").and_then(|g| g.get("data"))),
                &Values::new(),
            )?;
            let info = s.entry("connection".into()).or_default();
            if adding {
                info.insert("uuid".into(), string(&Uuid::generate().to_string()));
                info.insert("type".into(), string("vpn"));
                let fallback = schema::fields(&k)
                    .iter()
                    .filter(|f| f.required)
                    .find_map(|f| data.get(f.key).filter(|v| !v.is_empty()))
                    .map(String::as_str)
                    .unwrap_or_else(|| kind_label(&k));
                info.insert("id".into(), string(fallback));
            }
            let group = s.entry("vpn".into()).or_default();
            group.insert(
                "service-type".into(),
                string(&format!("org.freedesktop.NetworkManager.{k}")),
            );
            group.insert("data".into(), dictionary(data));
            if secrets.is_empty() {
                group.remove("secrets");
            } else {
                group.insert("secrets".into(), dictionary(secrets));
            }
            for fam in ["ipv4", "ipv6"] {
                s.entry(fam.into())
                    .or_default()
                    .entry("method".into())
                    .or_insert_with(|| string("auto"));
            }
        }
        let info = s.entry("connection".into()).or_default();
        if adding {
            info.insert("autoconnect".into(), false.into());
        }
        if !self.name.trim().is_empty() {
            info.insert("id".into(), string(self.name.trim()));
        }
        if self.shared {
            info.insert("permissions".into(), array(Vec::<String>::new()));
        } else {
            Scope::User(user).apply(info)?;
        }
        for fam in ["ipv4", "ipv6"] {
            let g = s.entry(fam.into()).or_default();
            if self.own_network_only {
                g.insert("never-default".into(), true.into());
            } else {
                g.remove("never-default");
            }
        }
        Ok(s)
    }
}
impl Client {
    pub async fn vpn_form(
        &self,
        plugins: &Plugins,
        new_kind: &str,
        path: Option<&OwnedObjectPath>,
    ) -> Reply<Form> {
        let s = match path {
            Some(p) => Some(self.settings(p).await?),
            None => None,
        };
        Ok(Form::read(plugins, new_kind, s.as_ref()))
    }
    pub async fn save_vpn(
        &self,
        plugins: &Plugins,
        path: Option<&OwnedObjectPath>,
        edit: &Edit,
        user: &str,
    ) -> Reply<OwnedObjectPath> {
        if let Some(p) = path {
            let old = self.settings(p).await?;
            let s = edit.settings(Some(&old), plugins, user).map_err(err)?;
            self.update(p, &s).await?;
            Ok(p.clone())
        } else {
            let s = edit.settings(None, plugins, user).map_err(err)?;
            self.add_connection(&s).await
        }
    }
    /// Only call in response to an explicit request for one profile. A readable profile without
    /// secrets is not an error; the caller can leave the editor's password fields empty.
    pub async fn vpn_secrets(
        &self,
        plugins: &Plugins,
        p: &OwnedObjectPath,
        user_session: Option<&Connection>,
    ) -> Reply<Secrets> {
        let s = self.settings(p).await?;
        let wg = kind(plugins, &s) == "wireguard";
        let group = if wg { "wireguard" } else { "vpn" };
        let remote: Settings = self
            .proxy(p.as_str(), CONNECTION, true)
            .call("GetSecrets", &(group,))
            .await
            .unwrap_or_default();
        let g = remote.get(group);
        let mut out = Secrets::default();
        if wg {
            out.wireguard_private_key = text(&remote, group, "private-key");
            for peer in get::<Vec<ip::Dict>>(g.and_then(|m| m.get("peers"))).unwrap_or_default() {
                if let (Some(k), Some(v)) = (
                    get::<String>(peer.get("public-key")),
                    get::<String>(peer.get("preshared-key")),
                ) {
                    out.wireguard_preshared.insert(k, v);
                }
            }
        } else {
            out.values = values(g.and_then(|m| m.get("secrets")));
            let uuid = text(&s, "connection", "uuid");
            if let Some(b) = user_session
                && !uuid.is_empty()
                && let Ok(m) = secret_reader::load(b, &uuid, secret_reader::Setting::Vpn).await
            {
                for (k, v) in m {
                    if let Ok(v) = String::from_utf8(v) {
                        out.values.insert(k, v);
                    }
                }
            }
        }
        Ok(out)
    }
}
#[derive(Default)]
pub struct Secrets {
    pub values: Values,
    pub wireguard_private_key: String,
    pub wireguard_preshared: Values,
}

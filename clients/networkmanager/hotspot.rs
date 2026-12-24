// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! A caller-owned hotspot settings page. Reading a saved password is explicit;
//! an unrelated daemon owner or profile is never allowed to inherit its cached password.
use super::*;
use std::io;
pub struct Configuration {
    generated: String,
    saved: String,
    profile_name: String,
    edited_name: Option<String>,
    edited_password: Option<String>,
    host: String,
    owner: String,
    profile: Option<OwnedObjectPath>,
}
impl Configuration {
    pub fn new(host_name: &str) -> io::Result<Self> {
        Ok(Self {
            generated: wifi::generated_password()?,
            saved: String::new(),
            profile_name: String::new(),
            edited_name: None,
            edited_password: None,
            host: if host_name.is_empty() || host_name == "localhost" {
                "Hotspot".into()
            } else {
                host_name.into()
            },
            owner: String::new(),
            profile: None,
        })
    }
    pub fn name(&self) -> &str {
        self.edited_name
            .as_deref()
            .unwrap_or(if self.profile_name.is_empty() {
                &self.host
            } else {
                &self.profile_name
            })
    }
    pub fn password(&self) -> &str {
        self.edited_password
            .as_deref()
            .unwrap_or(if self.saved.is_empty() {
                &self.generated
            } else {
                &self.saved
            })
    }
    pub fn set_name(&mut self, name: &str) {
        self.edited_name = (!name.is_empty()).then(|| name.to_owned());
    }
    pub fn set_password(&mut self, password: &str) {
        self.edited_password = (!password.is_empty()).then(|| password.to_owned());
    }
    pub fn name_valid(name: &str) -> bool {
        !name.is_empty() && name.len() <= 32
    }
    pub fn password_valid(password: &str) -> bool {
        wifi::psk_valid(password)
    }
    pub fn observe(&mut self, s: &Snapshot, locale: &str) {
        let profile = s.hotspot_connection().cloned();
        if profile != self.profile || self.owner != s.owner {
            self.saved.clear();
            self.profile = profile;
            self.owner = s.owner.clone();
        }
        self.profile_name = self
            .profile
            .as_ref()
            .and_then(|p| s.profiles.get(p))
            .and_then(|v| v.get("802-11-wireless"))
            .and_then(|m| get::<Vec<u8>>(m.get("ssid")))
            .map(|v| wifi::ssid_label(&v, locale))
            .unwrap_or_default();
    }
    /// Load only after a caller opens the hotspot configuration or requests a password.
    pub async fn load_saved_password(&mut self, c: &Client) -> Reply<()> {
        if self.owner != c.owner() {
            self.saved.clear();
            return Ok(());
        }
        let Some(p) = &self.profile else {
            return Ok(());
        };
        let m: Settings = c
            .proxy(p.as_str(), CONNECTION, false)
            .call("GetSecrets", &("802-11-wireless-security",))
            .await?;
        self.saved = m
            .get("802-11-wireless-security")
            .and_then(|g| get::<String>(g.get("psk").or_else(|| g.get("wep-key0"))))
            .unwrap_or_default();
        Ok(())
    }
}

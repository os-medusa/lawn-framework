// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::schema::{KINDS, Values};
use std::{fs, path::Path};
const PREFIX: &str = "org.freedesktop.NetworkManager.";
#[derive(Debug, PartialEq, Eq)]
pub struct Plugin {
    pub name: String,
    pub services: Vec<String>,
}
#[derive(Default)]
pub struct Plugins(pub Vec<Plugin>);
impl Plugins {
    /// Read .name files, never run or load the programs they name.
    pub fn read(dirs: &[&Path]) -> Self {
        let mut plugins = Vec::new();
        for d in dirs {
            let Ok(rd) = fs::read_dir(d) else { continue };
            let mut files = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|v| v == "name"))
                .collect::<Vec<_>>();
            files.sort();
            for f in files {
                let Ok(body) = fs::read_to_string(f) else {
                    continue;
                };
                let mut in_group = false;
                let mut p = Plugin {
                    name: String::new(),
                    services: Vec::new(),
                };
                for l in body.lines().map(str::trim) {
                    if l.starts_with('[') {
                        in_group = l == "[VPN Connection]";
                        continue;
                    }
                    if !in_group {
                        continue;
                    }
                    if let Some((k, v)) = l.split_once('=') {
                        let v = v.trim();
                        match k.trim() {
                            "name" => p.name = v.into(),
                            "service" => p.services.insert(0, v.into()),
                            "aliases" => p
                                .services
                                .extend(v.split(';').filter(|s| !s.is_empty()).map(str::to_string)),
                            _ => {}
                        }
                    }
                }
                if !p.name.is_empty() && !p.services.is_empty() {
                    plugins.push(p)
                }
            }
        }
        Self(plugins)
    }
    pub fn system() -> Self {
        Self::read(&[
            Path::new("/etc/NetworkManager/VPN"),
            Path::new("/usr/lib/NetworkManager/VPN"),
        ])
    }
    pub fn installed(&self, service: &str) -> bool {
        self.0
            .iter()
            .any(|p| p.services.iter().any(|s| s == service))
    }
    pub fn short_name<'a>(&'a self, service: &'a str) -> &'a str {
        self.0
            .iter()
            .find(|p| p.services.iter().any(|s| s == service))
            .map(|p| p.name.as_str())
            .unwrap_or_else(|| {
                service
                    .strip_prefix(PREFIX)
                    .unwrap_or_else(|| service.rsplit('.').next().unwrap_or(service))
            })
    }
    pub fn user_name_key(&self, service: &str, data: &Values) -> Option<&'static str> {
        let field = |k: &str| data.get(k).map_or("", String::as_str);
        match self.short_name(service) {
            "openvpn" if matches!(field("connection-type"), "password" | "password-tls") => {
                Some("username")
            }
            "l2tp" if matches!(field("user-auth-type"), "" | "password") => Some("user"),
            "pptp" | "sstp" | "fortisslvpn" => Some("user"),
            "vpnc" => Some("Xauth username"),
            "strongswan" if field("method") == "eap" => Some("user"),
            _ => None,
        }
    }
    pub fn manual_kinds(&self) -> Vec<Kind> {
        std::iter::once("wireguard")
            .chain(KINDS.iter().copied())
            .map(|k| Kind {
                kind: k,
                label: super::translation::tr(match k {
                    "strongswan" => "IPsec (strongSwan)",
                    "libreswan" => "IPsec (Libreswan)",
                    "ssh" => "SSH",
                    "iodine" => "DNS tunnel (iodine)",
                    _ => kind_label(k),
                }),
                installed: k == "wireguard" || self.installed(&format!("{PREFIX}{k}")),
                package: format!("network-manager-{k}"),
            })
            .collect()
    }
}
pub struct Kind {
    pub kind: &'static str,
    pub label: String,
    pub installed: bool,
    pub package: String,
}
pub fn kind_label(k: &str) -> &str {
    match k {
        "wireguard" => "WireGuard",
        "openvpn" => "OpenVPN",
        "l2tp" => "L2TP",
        "pptp" => "PPTP",
        "sstp" => "SSTP",
        "vpnc" => "Cisco VPN",
        "openconnect" => "OpenConnect",
        "strongswan" | "libreswan" => "IPsec",
        "fortisslvpn" => "Fortinet SSL VPN",
        "" => "VPN",
        s => s,
    }
}
pub fn failure_message(reason: u32) -> Option<String> {
    Some(super::translation::tr(match reason {
        1 | 2 | 9 | 11 => return None,
        3 => "The network connection was interrupted.",
        4 => "The VPN service stopped unexpectedly.",
        5 => "The VPN service returned invalid configuration.",
        6 => "The connection attempt timed out.",
        7 => "The VPN service did not start in time.",
        8 => "The VPN service failed to start.",
        10 => "Sign-in failed. Check the user name and password.",
        _ => "The VPN service reported an error.",
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plugin_names_and_manual_kinds() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("sample.name"),"[VPN Connection]\nname=openvpn\nservice=org.freedesktop.NetworkManager.openvpn\naliases=test.alias;test.alias2\n[libnm]\nname=ignore\n").unwrap();
        let p = Plugins::read(&[dir.path()]);
        assert!(p.installed("test.alias2"));
        let ks = p.manual_kinds();
        assert_eq!(ks.len(), 12);
        assert!(ks[0].installed && ks[1].installed);
        assert!(!p.installed("not.installed"));
        assert_eq!(p.short_name("test.alias"), "openvpn");
    }
    #[test]
    fn user_names() {
        let p = Plugins::default();
        assert_eq!(
            p.user_name_key(
                "org.freedesktop.NetworkManager.openvpn",
                &[("connection-type".into(), "password".into())].into()
            ),
            Some("username")
        );
        assert_eq!(p.user_name_key("openvpn", &Values::new()), None);
        assert_eq!(p.user_name_key("l2tp", &Values::new()), Some("user"));
        assert_eq!(
            p.user_name_key("vpnc", &Values::new()),
            Some("Xauth username")
        );
    }
    #[test]
    fn failure_reasons() {
        assert!(failure_message(2).is_none());
        assert!(failure_message(9).is_none());
        assert!(failure_message(10).is_some());
    }
}

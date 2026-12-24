// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Lossless edits to NetworkManager IPv4/IPv6 setting dictionaries.
use super::{
    Settings, Variant, VariantMap, get,
    translation::{format as translated, tr},
};
use lawn_toolkit::base::dbus::zvariant::{Array, Str, Type, Value};
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};
pub(super) type Dict = HashMap<String, Variant>;
pub(super) fn array<T: Type + Into<Value<'static>>>(v: Vec<T>) -> Variant {
    Variant::try_from(Array::from(v))
        .expect("serializable network setting without Unix file descriptors")
}
pub(super) fn string(v: &str) -> Variant {
    Str::from(v.to_string()).into()
}
pub(super) fn parse_ip(s: &str) -> Option<IpAddr> {
    if s.contains(':') {
        s.parse::<Ipv6Addr>().ok().map(IpAddr::V6)
    } else {
        let octets = s
            .split('.')
            .map(|p| {
                if p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()) {
                    None
                } else {
                    p.parse::<u8>().ok()
                }
            })
            .collect::<Option<Vec<_>>>()?;
        Some(IpAddr::V4(Ipv4Addr::from(
            <[u8; 4]>::try_from(octets).ok()?,
        )))
    }
}
fn host(s: &str, v4: bool) -> bool {
    parse_ip(s).is_some_and(|a| {
        a.is_ipv4() == v4 && !a.is_unspecified() && a != IpAddr::V4(Ipv4Addr::BROADCAST)
    })
}
fn prefix(s: &str, v4: bool) -> Option<u32> {
    if let Ok(n) = s.strip_prefix('/').unwrap_or(s).parse::<u32>() {
        return (1..=if v4 { 32 } else { 128 }).contains(&n).then_some(n);
    }
    let IpAddr::V4(mask) = parse_ip(s)? else {
        return None;
    };
    let mask = u32::from(mask);
    let n = mask.leading_ones();
    (v4 && n > 0 && n == mask.count_ones()).then_some(n)
}
fn mask(n: u32) -> String {
    if (1..=32).contains(&n) {
        Ipv4Addr::from(u32::MAX << (32 - n)).to_string()
    } else {
        String::new()
    }
}
fn words(s: &str) -> Vec<&str> {
    s.split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .collect()
}
fn server(s: &str) -> &str {
    s.split('#').next().unwrap_or(s)
}
pub fn configurable(m: &str) -> bool {
    matches!(m, "auto" | "manual" | "dhcp")
}
#[derive(Default, Debug, PartialEq, Eq, Clone)]
pub struct Family {
    pub method: String,
    pub address: String,
    pub mask_or_prefix: String,
    pub gateway: String,
}
impl Family {
    pub fn methods(&self, v4: bool) -> Vec<(&str, String)> {
        let mut methods = vec!["auto", "manual", "disabled"];
        if !methods.contains(&self.method.as_str()) {
            methods.push(&self.method)
        }
        methods
            .into_iter()
            .map(|s| {
                (
                    s,
                    tr(match s {
                        "auto" if v4 => "Automatic (DHCP)",
                        "auto" => "Automatic",
                        "manual" => "Manual",
                        "disabled" => "Off",
                        "dhcp" => "DHCP Only",
                        "link-local" => "Link-Local Only",
                        "shared" => "Shared to Other Computers",
                        "ignore" => "Left to the System",
                        s => s,
                    }),
                )
            })
            .collect()
    }
    fn differs(&self, old: &Self) -> bool {
        self.method.trim() != old.method.trim()
            || self.method.trim() == "manual"
                && (self.address.trim() != old.address.trim()
                    || self.mask_or_prefix.trim() != old.mask_or_prefix.trim()
                    || self.gateway.trim() != old.gateway.trim())
    }
}
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Form {
    pub ipv4: Family,
    pub ipv6: Family,
    pub automatic_dns: bool,
    pub dns: String,
}
impl Default for Form {
    fn default() -> Self {
        Self {
            ipv4: Family {
                method: "auto".into(),
                ..Default::default()
            },
            ipv6: Family {
                method: "auto".into(),
                ..Default::default()
            },
            automatic_dns: true,
            dns: String::new(),
        }
    }
}
fn family(s: Option<&VariantMap>, v4: bool) -> Family {
    let v = |key: &str| s.and_then(|m| m.get(key));
    let first = get::<Vec<Dict>>(v("address-data"))
        .and_then(|v| v.into_iter().next())
        .unwrap_or_default();
    let n = get(first.get("prefix")).unwrap_or(0);
    Family {
        method: get::<String>(v("method"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "auto".into()),
        address: get(first.get("address")).unwrap_or_default(),
        mask_or_prefix: if v4 {
            mask(n)
        } else if n > 0 {
            n.to_string()
        } else {
            String::new()
        },
        gateway: get(v("gateway")).unwrap_or_default(),
    }
}
pub fn form(settings: &Settings) -> Form {
    let mut dns = Vec::new();
    for f in ["ipv4", "ipv6"] {
        let Some(ip) = settings.get(f) else { continue };
        if ip.contains_key("dns-data") {
            dns.extend(get::<Vec<String>>(ip.get("dns-data")).unwrap_or_default());
        } else if f == "ipv4" {
            dns.extend(
                get::<Vec<u32>>(ip.get("dns"))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|n| Ipv4Addr::from(n.to_ne_bytes()).to_string()),
            );
        } else {
            dns.extend(
                get::<Vec<Vec<u8>>>(ip.get("dns"))
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|v| <[u8; 16]>::try_from(v).ok())
                    .map(|a| Ipv6Addr::from(a).to_string()),
            );
        }
    }
    let ipv4 = family(settings.get("ipv4"), true);
    let ipv6 = family(settings.get("ipv6"), false);
    let dns_family = if configurable(&ipv4.method) || !configurable(&ipv6.method) {
        "ipv4"
    } else {
        "ipv6"
    };
    Form {
        ipv4,
        ipv6,
        dns: dns.join(", "),
        automatic_dns: !get(settings
            .get(dns_family)
            .and_then(|s| s.get("ignore-auto-dns")))
        .unwrap_or(false),
    }
}
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Check {
    pub complete: bool,
    pub message: String,
}
pub fn check(f: &Form) -> Check {
    let mut complete = true;
    let mut message = String::new();
    let mut fail = |m: String| {
        if message.is_empty() {
            message = m
        }
    };
    for (v4, family) in [(true, &f.ipv4), (false, &f.ipv6)] {
        if family.method.trim() != "manual" {
            continue;
        }
        let a = family.address.trim();
        let p = family.mask_or_prefix.trim();
        let g = family.gateway.trim();
        if a.is_empty() {
            complete = false
        } else if !host(a, v4) {
            fail(translated(
                if v4 {
                    "{address} isn't an IPv4 address."
                } else {
                    "{address} isn't an IPv6 address."
                },
                &[("address", a)],
            ))
        }
        if v4 && p.is_empty() {
            complete = false
        } else if !p.is_empty() && prefix(p, v4).is_none() {
            fail(if v4 {
                translated("{mask} isn't a subnet mask.", &[("mask", p)])
            } else {
                tr("The prefix length must be a number from 1 to 128.")
            })
        }
        if !g.is_empty() && !host(g, v4) {
            fail(translated(
                "{address} isn't a router address.",
                &[("address", g)],
            ))
        }
    }
    for w in words(&f.dns) {
        let a = server(w);
        if host(a, true) {
            if !configurable(f.ipv4.method.trim()) {
                fail(tr(
                    "IPv4 name servers need IPv4 set to automatic or manual.",
                ))
            }
        } else if host(a, false) {
            if !configurable(f.ipv6.method.trim()) {
                fail(tr(
                    "IPv6 name servers need IPv6 set to automatic or manual.",
                ))
            }
        } else {
            fail(translated(
                "{address} isn't a name server address.",
                &[("address", w)],
            ))
        }
    }
    Check {
        complete: complete && message.is_empty(),
        message,
    }
}
pub fn settings(f: &Form, existing: &Settings) -> Result<(Settings, bool), String> {
    let checked = check(f);
    if !checked.complete {
        return Err(if checked.message.is_empty() {
            tr("Fill in the address and subnet mask.")
        } else {
            checked.message
        });
    }
    let old = form(existing);
    let dns_changed = f.automatic_dns != old.automatic_dns || words(&f.dns) != words(&old.dns);
    let mut changed = dns_changed;
    let mut profile = existing.clone();
    for (v4, k, fam, prev) in [
        (true, "ipv4", &f.ipv4, &old.ipv4),
        (false, "ipv6", &f.ipv6, &old.ipv6),
    ] {
        if fam.differs(prev) {
            changed = true;
            let ip = profile.entry(k.into()).or_default();
            let method = fam.method.trim();
            ip.insert("method".into(), string(method));
            ip.remove("addresses");
            ip.remove("gateway");
            if method == "manual" {
                let mut addresses = get::<Vec<Dict>>(ip.get("address-data")).unwrap_or_default();
                let address = Dict::from([
                    (
                        "address".into(),
                        string(&parse_ip(fam.address.trim()).unwrap().to_string()),
                    ),
                    (
                        "prefix".into(),
                        prefix(fam.mask_or_prefix.trim(), v4).unwrap_or(64).into(),
                    ),
                ]);
                if let Some(a) = addresses.first_mut() {
                    *a = address
                } else {
                    addresses.push(address)
                }
                ip.insert("address-data".into(), array(addresses));
                if let Some(g) = parse_ip(fam.gateway.trim()) {
                    ip.insert("gateway".into(), string(&g.to_string()));
                }
            } else if method != "shared" {
                ip.remove("address-data");
            }
            if !configurable(method) {
                for key in ["dns", "dns-data", "dns-search"] {
                    ip.remove(key);
                }
            }
        }
        if dns_changed {
            let ip = profile.entry(k.into()).or_default();
            let modern = ip.contains_key("dns-data");
            ip.remove("dns");
            ip.remove("dns-data");
            let servers = words(&f.dns)
                .into_iter()
                .filter(|w| parse_ip(server(w)).unwrap().is_ipv4() == v4)
                .collect::<Vec<_>>();
            if !servers.is_empty() {
                if modern {
                    ip.insert(
                        "dns-data".into(),
                        array(servers.into_iter().map(str::to_string).collect()),
                    );
                } else if v4 {
                    ip.insert(
                        "dns".into(),
                        array(
                            servers
                                .into_iter()
                                .filter_map(|s| match parse_ip(server(s))? {
                                    IpAddr::V4(a) => Some(u32::from_ne_bytes(a.octets())),
                                    _ => None,
                                })
                                .collect(),
                        ),
                    );
                } else {
                    ip.insert(
                        "dns".into(),
                        array(
                            servers
                                .into_iter()
                                .filter_map(|s| match parse_ip(server(s))? {
                                    IpAddr::V6(a) => Some(a.octets().to_vec()),
                                    _ => None,
                                })
                                .collect(),
                        ),
                    );
                }
            }
            if configurable(fam.method.trim()) {
                ip.insert("ignore-auto-dns".into(), (!f.automatic_dns).into());
            }
        }
    }
    Ok((profile, changed))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_and_unknown_methods() {
        let f = form(&Settings::new());
        assert!(f.automatic_dns && f.dns.is_empty());
        assert_eq!(f.ipv4.methods(true)[0].1, "Automatic (DHCP)");
        let mut f = f;
        f.ipv6.method = "ignore".into();
        assert_eq!(
            f.ipv6.methods(false).last().unwrap().1,
            "Left to the System"
        );
    }
    #[test]
    fn manual_changes_keep_other_addresses() {
        let mut f = Form {
            ipv4: Family {
                method: "manual".into(),
                address: "192.168.001.020".into(),
                mask_or_prefix: "255.255.255.0".into(),
                gateway: "192.168.1.1".into(),
            },
            ..Default::default()
        };
        let (s, changed) = settings(&f, &Settings::new()).unwrap();
        assert!(changed);
        let old = form(&s);
        assert_eq!(old.ipv4.address, "192.168.1.20");
        assert_eq!(old.ipv4.mask_or_prefix, "255.255.255.0");
        assert_eq!(
            s["ipv4"]["address-data"].value_signature().to_string(),
            "aa{sv}"
        );
        assert!(!settings(&old, &s).unwrap().1);
        let mut s = s;
        let mut a = get::<Vec<Dict>>(s["ipv4"].get("address-data")).unwrap();
        a.push([("address".into(), string("10.0.0.2"))].into());
        s.get_mut("ipv4")
            .unwrap()
            .insert("address-data".into(), array(a));
        f.ipv4.address = "192.168.1.30".into();
        let (s, _) = settings(&f, &s).unwrap();
        assert_eq!(
            get::<Vec<Dict>>(s["ipv4"].get("address-data"))
                .unwrap()
                .len(),
            2
        );
    }
    #[test]
    fn dns_format_preserves_server_name_when_supported() {
        let mut s = Settings::from([(
            "ipv4".into(),
            VariantMap::from([
                ("dns-data".into(), array(vec!["1.2.3.4#host".to_string()])),
                ("dns".into(), array(vec![0u32])),
            ]),
        )]);
        let mut f = form(&s);
        assert_eq!(f.dns, "1.2.3.4#host");
        f.dns = "9.9.9.9#dns.example, 2606::1".into();
        (s, _) = settings(&f, &s).unwrap();
        assert!(!s["ipv4"].contains_key("dns"));
        assert_eq!(s["ipv6"]["dns"].value_signature().to_string(), "aay");
        assert_eq!(form(&s).dns, f.dns);
        assert!(!settings(&f, &s).unwrap().1);
    }
    #[test]
    fn manual_validation() {
        let mut f = Form::default();
        f.ipv4.method = "manual".into();
        assert_eq!(
            check(&f),
            Check {
                complete: false,
                message: String::new()
            }
        );
        assert!(settings(&f, &Settings::new()).is_err());
        f.ipv4.address = "10.0.0.1".into();
        f.ipv4.mask_or_prefix = "255.0.255.0".into();
        assert!(!check(&f).message.is_empty());
        f.ipv4.mask_or_prefix = "/24".into();
        assert!(check(&f).complete);
        f.ipv6.method = "manual".into();
        f.ipv6.address = "fe80::4".into();
        assert!(check(&f).complete);
        f.ipv6.mask_or_prefix = "129".into();
        assert!(!check(&f).complete);
    }
    #[test]
    fn ipv6_only_dns_and_turn_off() {
        let mut f = Form::default();
        f.ipv4.method = "disabled".into();
        f.dns = "1.1.1.1".into();
        assert!(!check(&f).complete);
        f.dns = "2001:db8::2".into();
        f.automatic_dns = false;
        let (s, _) = settings(&f, &Settings::new()).unwrap();
        assert!(!form(&s).automatic_dns);
        let mut f = form(&s);
        f.ipv6.method = "disabled".into();
        f.dns.clear();
        let (s, _) = settings(&f, &s).unwrap();
        assert!(!s["ipv6"].contains_key("dns"));
    }
}

// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Import/export wg-quick configuration as data. Hooks are never executed.
//! This module transfers key strings; it does not implement cryptography.
use super::translation::{format as translated, tr};
use super::{
    Settings, VariantMap, get,
    ip::{Dict, array, parse_ip, string},
};
use lawn_toolkit::base::uuid::Uuid;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Clone, Default)]
pub struct Peer {
    pub public_key: String,
    pub preshared_key: String,
    pub has_preshared_key: bool,
    pub allowed_ips: String,
    pub endpoint: String,
    pub keepalive: String,
}
#[derive(Clone)]
pub struct Form {
    pub name: String,
    pub interface_name: String,
    pub private_key: String,
    pub addresses: String,
    pub dns: String,
    pub listen_port: String,
    pub fwmark: String,
    pub mtu: String,
    pub peer_routes: bool,
    pub peers: Vec<Peer>,
}
impl Default for Form {
    fn default() -> Self {
        Self {
            name: String::new(),
            interface_name: String::new(),
            private_key: String::new(),
            addresses: String::new(),
            dns: String::new(),
            listen_port: String::new(),
            fwmark: String::new(),
            mtu: String::new(),
            peer_routes: true,
            peers: Vec::new(),
        }
    }
}
fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(',').map(str::trim).filter(|v| !v.is_empty())
}
fn key(s: &str) -> bool {
    let t = s.trim_end_matches('=');
    s.len() - t.len() <= 2
        && t.len() == 43
        && t.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/'))
}
fn number(s: &str, max: u32, auto_base: bool) -> Option<u32> {
    if s.is_empty() || s.starts_with(['+', '-']) {
        return None;
    }
    let (base, n) = if auto_base && s.starts_with("0x") || auto_base && s.starts_with("0X") {
        (16, &s[2..])
    } else if auto_base && s.len() > 1 && s.starts_with('0') {
        (8, &s[1..])
    } else {
        (10, s)
    };
    u32::from_str_radix(n, base).ok().filter(|v| *v <= max)
}
fn address(s: &str) -> Option<(IpAddr, u32)> {
    let (a, p) = s.split_once('/').map_or((s, None), |(a, p)| (a, Some(p)));
    let a = parse_ip(a)?;
    let limit = if a.is_ipv4() { 32 } else { 128 };
    Some((
        a,
        match p {
            Some(p) => number(p, limit, false)?,
            None => limit,
        },
    ))
}
pub fn is_config(s: &str) -> bool {
    s.contains("[Interface]") && s.contains("PrivateKey")
}
fn comma(dst: &mut String, v: &str) {
    if !dst.is_empty() {
        dst.push(',')
    }
    dst.push_str(v)
}
pub fn import(s: &str, name: &str) -> Result<Settings, String> {
    let mut section = 0;
    let mut f = Form {
        name: name.into(),
        ..Default::default()
    };
    for (i, l) in s.lines().enumerate() {
        let l = l
            .split('#')
            .next()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect::<String>();
        if l.is_empty() {
            continue;
        }
        if l.eq_ignore_ascii_case("[Interface]") {
            section = 1;
            continue;
        }
        if l.eq_ignore_ascii_case("[Peer]") {
            section = 2;
            f.peers.push(Peer::default());
            continue;
        }
        let (k, v) = l.split_once('=').unwrap_or((&l, ""));
        let err = || {
            translated(
                "Line {line} has an invalid {key}.",
                &[
                    ("line", &(i + 1).to_string()),
                    (
                        "key",
                        if matches!(
                            k.to_ascii_lowercase().as_str(),
                            "privatekey"
                                | "address"
                                | "dns"
                                | "mtu"
                                | "listenport"
                                | "fwmark"
                                | "table"
                                | "preup"
                                | "predown"
                                | "postup"
                                | "postdown"
                                | "saveconfig"
                                | "publickey"
                                | "presharedkey"
                                | "endpoint"
                                | "allowedips"
                                | "persistentkeepalive"
                        ) {
                            k
                        } else {
                            "setting"
                        },
                    ),
                ],
            )
        };
        if section == 1 {
            match k.to_ascii_lowercase().as_str() {
                "privatekey" => {
                    if !key(v) {
                        return Err(err());
                    }
                    f.private_key = v.into()
                }
                "address" => {
                    if !words(v).all(|s| address(s).is_some()) {
                        return Err(err());
                    }
                    comma(&mut f.addresses, v)
                }
                "dns" => comma(&mut f.dns, v),
                "mtu" => {
                    number(v, u32::MAX, false).ok_or_else(err)?;
                    f.mtu = v.into()
                }
                "listenport" => {
                    number(v, 65535, false).ok_or_else(err)?;
                    f.listen_port = v.into()
                }
                "fwmark" => {
                    if v == "off" {
                        f.fwmark.clear()
                    } else {
                        number(v, u32::MAX, true).ok_or_else(err)?;
                        f.fwmark = v.into()
                    }
                }
                "table" => f.peer_routes = v != "off",
                "preup" | "predown" | "postup" | "postdown" | "saveconfig" => {}
                _ => return Err(err()),
            }
        } else if section == 2 {
            let p = f.peers.last_mut().unwrap();
            match k.to_ascii_lowercase().as_str() {
                "publickey" => {
                    if !key(v) {
                        return Err(err());
                    }
                    p.public_key = v.into()
                }
                "presharedkey" => {
                    if !key(v) {
                        return Err(err());
                    }
                    p.preshared_key = v.into()
                }
                "endpoint" => {
                    if !v.contains(':') {
                        return Err(err());
                    }
                    p.endpoint = v.into()
                }
                "allowedips" => comma(&mut p.allowed_ips, v),
                "persistentkeepalive" => {
                    p.keepalive = if v == "off" {
                        "0".into()
                    } else {
                        number(v, 65535, false).ok_or_else(err)?;
                        v.into()
                    }
                }
                _ => return Err(err()),
            }
        } else {
            return Err(translated(
                "Line {line} isn't part of a WireGuard configuration.",
                &[("line", &(i + 1).to_string())],
            ));
        }
    }
    if f.private_key.is_empty() {
        return Err(tr("The configuration has no private key."));
    }
    if f.peers.iter().any(|p| p.public_key.is_empty()) {
        return Err(tr("A peer has no public key."));
    }
    build(&f, &Settings::new(), true)
}
fn endpoint(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let mut x = s.to_owned();
    if s.parse::<Ipv6Addr>().is_ok()
        && s.rsplit_once(':')
            .is_none_or(|(p, _)| p.parse::<Ipv6Addr>().is_err())
    {
        x = format!("[{s}]")
    };
    if !x.contains(':') || x.ends_with(']') {
        x.push_str(":51820")
    }
    x
}
pub fn settings(f: &Form, existing: &Settings) -> Result<Settings, String> {
    build(f, existing, false)
}
fn build(f: &Form, existing: &Settings, imported: bool) -> Result<Settings, String> {
    let mut settings = existing.clone();
    let c = settings.entry("connection".into()).or_default();
    if !c.contains_key("uuid") {
        c.insert("uuid".into(), string(&Uuid::generate().to_string()));
        c.insert("type".into(), string("wireguard"));
    }
    if !f.name.trim().is_empty() {
        c.insert("id".into(), string(f.name.trim()));
    }
    let name = get::<String>(c.get("id")).unwrap_or_default();
    let iface = if f.interface_name.trim().is_empty() {
        name.as_str()
    } else {
        f.interface_name.trim()
    };
    let iface = iface
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(15)
        .collect::<String>();
    c.insert(
        "interface-name".into(),
        string(if iface.is_empty() { "wg0" } else { &iface }),
    );
    let w = settings.entry("wireguard".into()).or_default();
    let private = f.private_key.trim();
    if !private.is_empty() {
        if !key(private) {
            return Err(tr("The private key isn't a WireGuard key."));
        }
        w.insert("private-key".into(), string(private));
    } else if !w.contains_key("private-key-flags") {
        return Err(tr("Enter the private key."));
    }
    w.insert("private-key-flags".into(), 0u32.into());
    for (field, text, limit, auto) in [
        ("listen-port", &f.listen_port, 65535, false),
        ("fwmark", &f.fwmark, u32::MAX, true),
        ("mtu", &f.mtu, u32::MAX, false),
    ] {
        let n = if text.is_empty() {
            0
        } else {
            number(text, limit, auto).ok_or_else(|| {
                tr(match field {
                    "listen-port" => "The listen port must be a number up to 65535.",
                    "fwmark" => "The firewall mark must be a number.",
                    _ => "The MTU must be a number.",
                })
            })?
        };
        w.insert(field.into(), n.into());
    }
    w.insert("peer-routes".into(), f.peer_routes.into());
    let stored = get::<Vec<Dict>>(w.get("peers")).unwrap_or_default();
    let mut peers = Vec::<Dict>::new();
    if f.peers.is_empty() && !imported {
        return Err(tr("Add the server as a peer."));
    }
    for p in &f.peers {
        let pk = p.public_key.trim();
        if !key(pk) {
            return Err(tr("A peer's public key isn't a WireGuard key."));
        }
        let mut peer = Dict::from([("public-key".into(), string(pk))]);
        let psk = p.preshared_key.trim();
        if !psk.is_empty() {
            if !key(psk) {
                return Err(tr("A peer's preshared key isn't a WireGuard key."));
            }
            peer.insert("preshared-key".into(), string(psk));
            peer.insert("preshared-key-flags".into(), 0u32.into());
        } else if p.has_preshared_key
            && let Some(original) = stored.iter().find(|p| {
                get::<String>(p.get("public-key")).as_deref() == Some(pk)
                    && p.contains_key("preshared-key-flags")
            })
        {
            peer.insert("preshared-key-flags".into(), 0u32.into());
            if let Some(v) = original.get("preshared-key") {
                peer.insert("preshared-key".into(), v.clone());
            }
        }
        let ep = if imported {
            p.endpoint.clone()
        } else {
            endpoint(p.endpoint.trim())
        };
        if !ep.is_empty() {
            peer.insert("endpoint".into(), string(&ep));
        }
        let mut allowed = words(&p.allowed_ips).map(str::to_owned).collect::<Vec<_>>();
        if !imported {
            if let Some(s) = allowed.iter().find(|s| address(s).is_none()) {
                return Err(translated(
                    "{address} isn't a network, like 10.0.0.0/24.",
                    &[("address", s)],
                ));
            }
            if allowed.is_empty() {
                allowed = vec!["0.0.0.0/0".into(), "::/0".into()]
            }
        }
        if !allowed.is_empty() {
            peer.insert("allowed-ips".into(), array(allowed));
        }
        if !p.keepalive.is_empty() || !imported {
            let n = if p.keepalive.is_empty() {
                0
            } else {
                number(&p.keepalive, 65535, false)
                    .ok_or_else(|| tr("The keepalive must be a number of seconds up to 65535."))?
            };
            peer.insert("persistent-keepalive".into(), n.into());
        }
        peers.push(peer);
    }
    w.insert("peers".into(), array(peers));
    let mut addresses = [Vec::<Dict>::new(), Vec::<Dict>::new()];
    for s in words(&f.addresses) {
        let (a, n) = address(s).ok_or_else(|| {
            translated(
                "{address} isn't an address with a prefix, like 10.0.0.2/24.",
                &[("address", s)],
            )
        })?;
        addresses[usize::from(a.is_ipv6())].push(
            [
                ("address".into(), string(&a.to_string())),
                ("prefix".into(), n.into()),
            ]
            .into(),
        )
    }
    if !imported && addresses.iter().all(|a| a.is_empty()) {
        return Err(tr("Enter the address."));
    }
    let (mut v4, mut v6, mut search) = (Vec::new(), Vec::new(), Vec::new());
    for s in words(&f.dns) {
        match parse_ip(s) {
            Some(IpAddr::V4(a)) => v4.push(u32::from_ne_bytes(a.octets())),
            Some(IpAddr::V6(a)) => v6.push(a.octets().to_vec()),
            None => search.push(s.to_string()),
        }
    }
    if search.is_empty() {
        search.push("~".into())
    }
    for (i, addrs) in addresses.into_iter().enumerate() {
        let ip = settings
            .entry(if i == 0 { "ipv4".into() } else { "ipv6".into() })
            .or_default();
        for k in [
            "address-data",
            "addresses",
            "dns",
            "dns-data",
            "dns-search",
            "gateway",
        ] {
            ip.remove(k);
        }
        ip.insert(
            "method".into(),
            string(if addrs.is_empty() {
                "disabled"
            } else {
                "manual"
            }),
        );
        if addrs.is_empty() {
            continue;
        }
        ip.insert("address-data".into(), array(addrs));
        if i == 0 && !v4.is_empty() {
            ip.insert("dns".into(), array(std::mem::take(&mut v4)));
        } else if i == 1 && !v6.is_empty() {
            ip.insert("dns".into(), array(std::mem::take(&mut v6)));
        } else {
            continue;
        }
        ip.insert("dns-search".into(), array(search.clone()));
    }
    Ok(settings)
}
pub fn form(profile: &Settings) -> Form {
    let empty = VariantMap::new();
    let c = profile.get("connection").unwrap_or(&empty);
    let w = profile.get("wireguard").unwrap_or(&empty);
    let mut dns = Vec::new();
    let mut adds = Vec::new();
    for (i, k) in ["ipv4", "ipv6"].iter().enumerate() {
        let Some(ip) = profile.get(*k) else { continue };
        for a in get::<Vec<Dict>>(ip.get("address-data")).unwrap_or_default() {
            if let (Some(addr), Some(n)) =
                (get::<String>(a.get("address")), get::<u32>(a.get("prefix")))
            {
                adds.push(format!("{addr}/{n}"))
            }
        }
        if i == 0 {
            dns.extend(
                get::<Vec<u32>>(ip.get("dns"))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|n| Ipv4Addr::from(n.to_ne_bytes()).to_string()),
            )
        } else {
            dns.extend(
                get::<Vec<Vec<u8>>>(ip.get("dns"))
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|a| <[u8; 16]>::try_from(a).ok())
                    .map(|a| Ipv6Addr::from(a).to_string()),
            )
        }
        for d in get::<Vec<String>>(ip.get("dns-search")).unwrap_or_default() {
            if d != "~" && !dns.contains(&d) {
                dns.push(d)
            }
        }
    }
    let n = |key: &str| {
        get::<u32>(w.get(key))
            .filter(|n| *n > 0)
            .map(|n| n.to_string())
            .unwrap_or_default()
    };
    Form {
        name: get(c.get("id")).unwrap_or_default(),
        interface_name: get(c.get("interface-name")).unwrap_or_default(),
        addresses: adds.join(", "),
        dns: dns.join(", "),
        listen_port: n("listen-port"),
        mtu: n("mtu"),
        fwmark: n("fwmark"),
        peer_routes: get(w.get("peer-routes")).unwrap_or(true),
        peers: get::<Vec<Dict>>(w.get("peers"))
            .unwrap_or_default()
            .into_iter()
            .map(|p| Peer {
                public_key: get(p.get("public-key")).unwrap_or_default(),
                endpoint: get(p.get("endpoint")).unwrap_or_default(),
                has_preshared_key: p.contains_key("preshared-key")
                    || get::<u32>(p.get("preshared-key-flags")).is_some_and(|f| f & 4 == 0),
                allowed_ips: get::<Vec<String>>(p.get("allowed-ips"))
                    .unwrap_or_default()
                    .join(", "),
                keepalive: get::<u32>(p.get("persistent-keepalive"))
                    .filter(|v| *v > 0)
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}
/// Export is explicit: unlike form(), the returned string contains credentials.
/// Reject line breaks to prevent settings values from injecting configuration directives.
pub fn export(profile: &Settings) -> Result<String, String> {
    let f = form(profile);
    let w = profile.get("wireguard").ok_or("No WireGuard setting.")?;
    let secret = get::<String>(w.get("private-key"))
        .filter(|s| key(s))
        .ok_or("Private key unavailable.")?;
    let mut out = String::new();
    fn line(out: &mut String, k: &str, v: &str) -> Result<(), String> {
        if v.contains(['\r', '\n']) {
            return Err("Invalid line break in WireGuard profile.".into());
        }
        if !v.is_empty() {
            out.push_str(&format!("{k} = {v}\n"))
        }
        Ok(())
    }
    out.push_str("[Interface]\n");
    for (k, v) in [
        ("PrivateKey", secret.as_str()),
        ("Address", &f.addresses),
        ("DNS", &f.dns),
        ("ListenPort", &f.listen_port),
        ("FwMark", &f.fwmark),
        ("MTU", &f.mtu),
        ("Table", if f.peer_routes { "" } else { "off" }),
    ] {
        line(&mut out, k, v)?;
    }
    for (p, row) in get::<Vec<Dict>>(w.get("peers"))
        .unwrap_or_default()
        .iter()
        .zip(&f.peers)
    {
        out.push_str("\n[Peer]\n");
        let psk = get::<String>(p.get("preshared-key")).unwrap_or_default();
        for (k, v) in [
            ("PublicKey", &row.public_key),
            ("PresharedKey", &psk),
            ("Endpoint", &row.endpoint),
            ("AllowedIPs", &row.allowed_ips),
            ("PersistentKeepalive", &row.keepalive),
        ] {
            line(&mut out, k, v)?
        }
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    #[test]
    fn read_and_export() {
        let cfg = format!(
            "[Interface]\nPrivateKey={KEY}\nAddress=10.99.0.2/24, fd00::2\nDNS=10.99.0.1,corp.example\nPostUp=ignored\n[Peer]\nPublicKey={KEY}\nAllowedIPs=10.99.0.0/24\nEndpoint=vpn.example:51820\nPersistentKeepalive=25"
        );
        let s = import(&cfg, "Cafe (Tokyo)").unwrap();
        let f = form(&s);
        assert_eq!(f.interface_name, "CafeTokyo");
        assert!(f.private_key.is_empty());
        assert_eq!(f.addresses, "10.99.0.2/24, fd00::2/128");
        assert_eq!(f.peers[0].keepalive, "25");
        let out = export(&s).unwrap();
        assert!(!out.contains("PostUp"));
        assert_eq!(import(&out, "Cafe").unwrap()["wireguard"], s["wireguard"]);
    }
    #[test]
    fn edit_and_keep_search() {
        let mut f = Form {
            name: "Home".into(),
            private_key: KEY.into(),
            addresses: "10.0.0.2/24, fd00::2/64".into(),
            dns: "10.0.0.1, fd00::1, corp.example".into(),
            mtu: "1420".into(),
            peer_routes: false,
            peers: vec![Peer {
                public_key: KEY.into(),
                endpoint: "2001:db8::1".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut s = settings(&f, &Settings::new()).unwrap();
        for _ in 0..2 {
            f = form(&s);
            assert_eq!(f.dns, "10.0.0.1, corp.example, fd00::1");
            assert!(f.private_key.is_empty());
            assert_eq!(f.peers[0].endpoint, "[2001:db8::1]:51820");
            let old = s["connection"]["uuid"].clone();
            s = settings(&f, &s).unwrap();
            assert_eq!(s["connection"]["uuid"], old);
            assert_eq!(
                get::<String>(s["wireguard"].get("private-key")).unwrap(),
                KEY
            );
        }
        assert!(export(&s).unwrap().contains("Table = off"));
    }
    #[test]
    fn invalid_input() {
        assert!(!is_config("client\nremote host"));
        assert!(import("[Interface]\nPrivateKey=short", "x").is_err());
        assert!(import(&format!("[Interface]\nPrivateKey={KEY}\nFoo=1"), "x").is_err());
        assert!(
            settings(
                &Form {
                    private_key: KEY.into(),
                    addresses: "1.2.3.4/40".into(),
                    ..Default::default()
                },
                &Settings::new()
            )
            .is_err()
        );
    }
}

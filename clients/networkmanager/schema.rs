// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! NetworkManager VPN editor schema. Unknown profile keys and non-visible controls survive edits.
use super::translation::{format as translated, tr};
use std::collections::BTreeMap;
#[path = "schema_data.rs"]
mod data;
pub type Values = BTreeMap<String, String>;
pub const KINDS: &[&str] = &[
    "openvpn",
    "openconnect",
    "vpnc",
    "l2tp",
    "pptp",
    "sstp",
    "strongswan",
    "libreswan",
    "fortisslvpn",
    "ssh",
    "iodine",
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
    Text,
    Password,
    File,
    Choice,
    Bool,
    Number,
}
#[derive(Debug, Copy, Clone)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub ty: FieldType,
    pub section: &'static str,
    pub advanced: bool,
    pub required: bool,
    pub placeholder: &'static str,
    pub default_value: &'static str,
    pub show_when: &'static str,
    pub true_value: &'static str,
    pub false_value: &'static str,
    pub inverted: bool,
    pub exclusive_keys: bool,
    pub allow_not_required: bool,
    pub legacy_type_key: &'static str,
    pub choices: &'static [(&'static str, &'static str)],
    pub also_set: &'static [(&'static str, &'static str)],
    pub range: (i32, i32),
}
impl Field {
    const EMPTY: Self = Self {
        key: "",
        label: "",
        ty: FieldType::Text,
        section: "",
        advanced: false,
        required: false,
        placeholder: "",
        default_value: "",
        show_when: "",
        true_value: "yes",
        false_value: "",
        inverted: false,
        exclusive_keys: false,
        allow_not_required: false,
        legacy_type_key: "",
        choices: &[],
        also_set: &[],
        range: (0, 0),
    };
}
pub fn fields(kind: &str) -> &'static [Field] {
    data::fields(kind)
}
pub fn import_patterns(kind: &str) -> &'static [&'static str] {
    match kind {
        "openvpn" => &["*.ovpn", "*.conf"],
        "vpnc" => &["*.pcf"],
        "l2tp" | "openconnect" | "libreswan" => &["*.conf"],
        _ => &[],
    }
}
pub fn exportable(kind: &str) -> bool {
    !import_patterns(kind).is_empty()
}
fn boolean(s: &str) -> bool {
    !s.is_empty() && s != "0" && !s.eq_ignore_ascii_case("false")
}
fn val<'a>(data: &'a Values, key: &str) -> &'a str {
    data.get(key).map_or("", String::as_str)
}
pub fn shown(field: &Field, fields: &[Field], values: &Values) -> bool {
    let Some((key, accepted)) = field.show_when.split_once('=') else {
        return true;
    };
    let value = fields
        .iter()
        .find(|f| f.key == key)
        .map_or("", |f| match f.ty {
            FieldType::Bool => {
                if boolean(val(values, key)) != f.inverted {
                    f.true_value
                } else {
                    f.false_value
                }
            }
            _ => values.get(key).map_or(f.default_value, String::as_str),
        });
    accepted.split('|').any(|v| v == value)
}
pub struct FormField {
    pub field: &'static Field,
    pub label: String,
    pub placeholder: String,
    pub section: String,
    pub value: String,
    pub checked: bool,
    pub storage: u32,
    pub choices: Vec<(String, String)>,
}
pub fn form_fields(kind: &str, data: &Values) -> Vec<FormField> {
    fields(kind)
        .iter()
        .map(|f| {
            let v = val(data, f.key);
            let mut out = FormField {
                field: f,
                label: tr(f.label),
                section: tr(f.section),
                placeholder: tr(f.placeholder),
                value: String::new(),
                checked: false,
                storage: 0,
                choices: f
                    .choices
                    .iter()
                    .map(|(v, l)| (v.to_string(), super::translation::choice(l)))
                    .collect(),
            };
            match f.ty {
                FieldType::Bool => {
                    out.checked = ((if v.is_empty() { f.default_value } else { v }) == f.true_value)
                        != f.inverted
                }
                FieldType::Choice => {
                    let v = if f.exclusive_keys {
                        f.choices
                            .iter()
                            .rev()
                            .map(|(k, _)| *k)
                            .find(|k| !k.is_empty() && val(data, k) == "yes")
                            .unwrap_or("")
                    } else if v.is_empty() {
                        f.default_value
                    } else {
                        v
                    };
                    out.value = v.into();
                    if !out.choices.iter().any(|(k, _)| k == v) {
                        out.choices.push((v.into(), v.into()))
                    }
                }
                FieldType::Password => {
                    out.storage = match val(data, &format!("{}-flags", f.key)) {
                        "" => 1,
                        v => v.parse().unwrap_or(0),
                    }
                }
                _ => out.value = v.into(),
            };
            out
        })
        .collect()
}
/// Returns edited data/secrets only after validation succeeds; secret values never appear in errors.
pub fn apply(
    kind: &str,
    values: &Values,
    storage: &BTreeMap<String, u32>,
    secrets: &Values,
    shared: bool,
    existing: &Values,
    existing_secrets: &Values,
) -> Result<(Values, Values), String> {
    let list = fields(kind);
    if list.is_empty() {
        return Err(tr("This kind of VPN can't be set up by hand."));
    }
    let mut data = existing.clone();
    let mut saved = existing_secrets.clone();
    for f in list.iter().filter(|f| shown(f, list, values)) {
        let raw = val(values, f.key);
        let v = raw.trim();
        match f.ty {
            FieldType::Bool => {
                let on = boolean(raw) != f.inverted;
                if on {
                    data.insert(f.key.into(), f.true_value.into());
                } else if !f.false_value.is_empty() && f.false_value != f.default_value {
                    data.insert(f.key.into(), f.false_value.into());
                } else {
                    data.remove(f.key);
                }
                for (key, x) in f.also_set {
                    if on {
                        data.insert((*key).into(), (*x).into());
                    } else {
                        data.remove(*key);
                    }
                }
            }
            FieldType::Choice if f.exclusive_keys => {
                for (k, _) in f.choices {
                    if !k.is_empty() {
                        data.remove(*k);
                    }
                }
                if !v.is_empty() {
                    data.insert(v.into(), "yes".into());
                }
            }
            FieldType::Choice => {
                if v.is_empty() || v == f.default_value {
                    data.remove(f.key);
                } else {
                    data.insert(f.key.into(), v.into());
                }
            }
            FieldType::Password => {
                let flags = storage.get(f.key).copied().unwrap_or(u32::from(!shared));
                data.insert(format!("{}-flags", f.key), flags.to_string());
                if !f.legacy_type_key.is_empty() {
                    data.insert(
                        f.legacy_type_key.into(),
                        (if flags & 4 != 0 {
                            "unused"
                        } else if flags & 2 != 0 {
                            "ask"
                        } else {
                            "save"
                        })
                        .into(),
                    );
                }
                if flags & 6 != 0 {
                    saved.remove(f.key);
                } else if let Some(s) = secrets.get(f.key).filter(|s| !s.is_empty()) {
                    saved.insert(f.key.into(), s.clone());
                }
            }
            _ => {
                if f.ty == FieldType::Number
                    && !v.is_empty()
                    && !v.parse::<i32>().is_ok_and(|n| {
                        f.range.0 >= f.range.1 || (f.range.0..=f.range.1).contains(&n)
                    })
                {
                    return Err(translated(
                        "{field} must be a number from {minimum} to {maximum}.",
                        &[
                            ("field", &tr(f.label)),
                            ("minimum", &f.range.0.to_string()),
                            ("maximum", &f.range.1.to_string()),
                        ],
                    ));
                }
                if f.required && v.is_empty() {
                    return Err(tr(match f.key {
                        "remote" | "gateway" | "IPSec gateway" | "address" | "right" => {
                            "Enter the server."
                        }
                        "IPSec ID" => "Enter the group name.",
                        "remote-ip" => "Enter the remote IP address.",
                        "local-ip" => "Enter the local IP address.",
                        "netmask" => "Enter the netmask.",
                        "topdomain" => "Enter the tunnel domain.",
                        _ => {
                            return Err(translated(
                                "Fill in “{field}”.",
                                &[("field", &tr(f.label))],
                            ));
                        }
                    }));
                }
                if v.is_empty() {
                    data.remove(f.key);
                } else {
                    data.insert(f.key.into(), v.into());
                }
            }
        }
    }
    Ok((data, saved))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn vals(a: &[(&str, &str)]) -> Values {
        a.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }
    fn field(kind: &str, d: &Values, k: &str) -> FormField {
        form_fields(kind, d)
            .into_iter()
            .find(|f| f.field.key == k)
            .unwrap()
    }
    #[test]
    fn every_kind_has_a_server_field() {
        assert_eq!(KINDS.len(), 11);
        assert_eq!(KINDS.iter().map(|k| fields(k).len()).sum::<usize>(), 269);
        for k in KINDS {
            let fs = fields(k);
            assert!(fs.iter().any(|f| f.required));
            assert!(fs.iter().all(|f| !f.key.is_empty()
                && !f.label.is_empty()
                && (f.ty != FieldType::Choice || f.choices.len() >= 2)));
        }
        assert!(fields("wireguard").is_empty());
        assert!(exportable("openvpn"));
        assert!(!exportable("pptp"));
    }
    #[test]
    fn required_fields_are_checked() {
        let e = Values::new();
        for (k, v, err) in [
            ("openvpn", e.clone(), "server"),
            ("wireguard", e.clone(), "kind"),
            (
                "openvpn",
                vals(&[("remote", "example.test"), ("port", "70000")]),
                "Port",
            ),
        ] {
            assert!(
                apply(k, &v, &Default::default(), &e, false, &e, &e)
                    .unwrap_err()
                    .contains(err)
            );
        }
    }
    #[test]
    fn openvpn_round_trip() {
        let values = vals(&[
            ("remote", " vpn.example.test "),
            ("connection-type", "password-tls"),
            ("proto-tcp", "true"),
            ("port", "443"),
            ("compress", "lz4"),
            ("proxy-server", "unused"),
        ]);
        let typed = vals(&[("password", "fixture"), ("cert-pass", "ignored")]);
        let e = Values::new();
        let (d, s) = apply(
            "openvpn",
            &values,
            &[("cert-pass".into(), 4)].into(),
            &typed,
            false,
            &e,
            &e,
        )
        .unwrap();
        assert_eq!(d["remote"], "vpn.example.test");
        assert!(!d.contains_key("proxy-server"));
        assert_eq!(d["password-flags"], "1");
        assert_eq!(s, vals(&[("password", "fixture")]));
        assert!(field("openvpn", &d, "proto-tcp").checked);
        assert_eq!(field("openvpn", &d, "compress").value, "lz4");
        assert_eq!(field("openvpn", &d, "cert-pass").storage, 4);
        assert!(field("openvpn", &d, "password").value.is_empty());
        let (d, s) = apply(
            "openvpn",
            &values,
            &[("password".into(), 2)].into(),
            &e,
            true,
            &e,
            &e,
        )
        .unwrap();
        assert_eq!(d["cert-pass-flags"], "0");
        assert!(s.is_empty());
    }
    #[test]
    fn unknown_and_hidden_keys_survive() {
        let e = Values::new();
        let old = vals(&[
            ("tls-remote", "legacy"),
            ("proxy-server", "saved"),
            ("cipher", "old"),
        ]);
        let (d, _) = apply(
            "openvpn",
            &vals(&[("remote", "new")]),
            &Default::default(),
            &e,
            false,
            &old,
            &e,
        )
        .unwrap();
        assert_eq!(d["tls-remote"], "legacy");
        assert_eq!(d["proxy-server"], "saved");
        assert!(!d.contains_key("cipher"));
        assert_eq!(
            field("openvpn", &vals(&[("auth", "other")]), "auth")
                .choices
                .last()
                .unwrap()
                .0,
            "other"
        );
    }
    #[test]
    fn ppp_options_inverted_and_exclusive() {
        let e = Values::new();
        let (d, _) = apply(
            "pptp",
            &vals(&[
                ("gateway", "gw"),
                ("refuse-pap", "false"),
                ("refuse-chap", "true"),
                ("require-mppe", "require-mppe-128"),
                ("lcp-echo-interval", "true"),
            ]),
            &Default::default(),
            &e,
            false,
            &e,
            &e,
        )
        .unwrap();
        assert_eq!(d["refuse-pap"], "yes");
        assert!(!d.contains_key("refuse-chap"));
        assert_eq!(d["lcp-echo-failure"], "5");
        assert_eq!(d["lcp-echo-interval"], "30");
        assert_eq!(field("pptp", &d, "require-mppe").value, "require-mppe-128");
        let (d, _) = apply(
            "pptp",
            &vals(&[("gateway", "gw"), ("require-mppe", "require-mppe")]),
            &Default::default(),
            &e,
            false,
            &d,
            &e,
        )
        .unwrap();
        assert!(!d.contains_key("require-mppe-128"));
        assert!(!d.contains_key("lcp-echo-failure"));
    }
    #[test]
    fn sstp_defaults() {
        let e = Values::new();
        assert!(field("sstp", &e, "tls-ext").checked);
        assert!(!field("sstp", &e, "refuse-pap").checked);
        let (d, _) = apply(
            "sstp",
            &vals(&[("gateway", "gw"), ("refuse-pap", "true")]),
            &Default::default(),
            &e,
            false,
            &e,
            &e,
        )
        .unwrap();
        assert_eq!(d["tls-ext"], "no");
        assert!(!d.contains_key("refuse-pap"));
        assert_eq!(d["refuse-chap"], "yes");
    }
    #[test]
    fn legacy_type_keys() {
        let e = Values::new();
        let (d, s) = apply(
            "vpnc",
            &vals(&[
                ("IPSec gateway", "gw"),
                ("IPSec ID", "group"),
                ("IKE Authmode", "true"),
            ]),
            &[("Xauth password".into(), 2), ("IPSec secret".into(), 4)].into(),
            &vals(&[("Xauth password", "ignored")]),
            false,
            &e,
            &e,
        )
        .unwrap();
        assert!(s.is_empty());
        assert_eq!(d["xauth-password-type"], "ask");
        assert_eq!(d["ipsec-secret-type"], "unused");
        assert_eq!(d["IKE Authmode"], "hybrid");
    }
    #[test]
    fn forti_otp_flags() {
        let e = Values::new();
        let (d, _) = apply(
            "fortisslvpn",
            &vals(&[
                ("gateway", "gw"),
                ("otp-flags", "true"),
                ("2fa-flags", "true"),
            ]),
            &Default::default(),
            &e,
            false,
            &e,
            &e,
        )
        .unwrap();
        assert_eq!(d["otp-flags"], "2");
        assert_eq!(d["2fa-flags"], "1");
        assert!(field("fortisslvpn", &d, "otp-flags").checked);
    }
    #[test]
    fn conditions_accept_empty() {
        let fs = fields("l2tp");
        let user = fs.iter().find(|f| f.key == "user").unwrap();
        assert!(shown(user, fs, &Values::new()));
        assert!(!shown(user, fs, &vals(&[("user-auth-type", "tls")])));
    }
}

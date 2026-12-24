// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Wi-Fi display, credential validation and advertised capabilities; SSID bytes
//! are the identifier, never their lossy presentation.
use std::io::{self, Read};
pub fn ssid_key(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(&[0]).unwrap_or(bytes)
}
pub fn ssid_hidden(bytes: &[u8]) -> bool {
    bytes == b" " || bytes.iter().all(|b| *b == 0)
}
pub fn ssid_bytes(name: &str) -> &[u8] {
    let mut n = name.len().min(32);
    while !name.is_char_boundary(n) {
        n -= 1
    }
    &name.as_bytes()[..n]
}
/// Pass the caller's locale name (e.g. "zh_CN.UTF-8") for legacy router names.
pub fn ssid_label(bytes: &[u8], language: &str) -> String {
    use std::ffi::{CStr, CString};
    fn decode(raw: &[u8], charset: &CStr) -> Option<String> {
        // SAFETY: single-owner conversion descriptor, bounded buffers, both pointers
        // stay valid across iconv and are never used after backing vectors move.
        let cd = unsafe { libc::iconv_open(c"UTF-8".as_ptr(), charset.as_ptr()) };
        if cd as isize == -1 {
            return None;
        }
        let mut input = raw.to_vec();
        let mut output = vec![0u8; raw.len().checked_mul(4)?.checked_add(4)?];
        let (mut src, mut dst) = (input.as_mut_ptr().cast(), output.as_mut_ptr().cast());
        let (mut src_left, mut dst_left) = (input.len(), output.len());
        let n = unsafe { libc::iconv(cd, &mut src, &mut src_left, &mut dst, &mut dst_left) };
        unsafe { libc::iconv_close(cd) };
        if n == usize::MAX || src_left != 0 {
            return None;
        }
        output.truncate(output.len() - dst_left);
        String::from_utf8(output).ok()
    }
    let raw = ssid_key(bytes);
    let text = std::str::from_utf8(raw)
        .map(str::to_owned)
        .unwrap_or_else(|_| {
            let locale = language
                .split(['.', '@'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let charsets: &[&str] = match locale.as_str() {
                "zh_cn" | "zh_sg" => &["GB18030"],
                "zh_tw" | "zh_hk" | "zh_mo" => &["BIG5-HKSCS", "EUC-TW"],
                _ => match locale.split('_').next().unwrap_or("") {
                    "ja" => &["CP932", "EUC-JP", "ISO-2022-JP"],
                    "ko" => &["CP949", "ISO-2022-KR", "JOHAB"],
                    "uk" => &["WINDOWS-1251", "KOI8-U"],
                    "ru" | "be" | "bg" | "mk" | "sr" => &["WINDOWS-1251", "KOI8-R", "ISO-8859-5"],
                    "cs" | "hr" | "hu" | "pl" | "ro" | "sh" | "sk" | "sl" => {
                        &["WINDOWS-1250", "ISO-8859-2"]
                    }
                    "et" | "lt" | "lv" => &["WINDOWS-1257", "ISO-8859-13"],
                    "el" => &["WINDOWS-1253", "ISO-8859-7"],
                    "he" | "iw" => &["WINDOWS-1255", "ISO-8859-8"],
                    "ar" => &["WINDOWS-1256", "ISO-8859-6"],
                    "th" => &["WINDOWS-874"],
                    "tr" => &["WINDOWS-1254", "ISO-8859-9"],
                    _ => &[],
                },
            };
            charsets
                .iter()
                .find_map(|s| decode(raw, &CString::new(*s).expect("constant charset")))
                .unwrap_or_else(|| raw.iter().copied().map(char::from).collect())
        });
    text.chars()
        .map(|c| if c.is_control() { '�' } else { c })
        .collect()
}
pub fn strength_step(s: i32) -> u8 {
    match s {
        ..=0 => 0,
        1..=33 => 33,
        34..=66 => 66,
        _ => 100,
    }
}
pub fn strength_icon(s: i32) -> String {
    format!("network-wireless-connected-{:02}", strength_step(s))
}
pub fn psk_valid(s: &str) -> bool {
    matches!(s.len(), 8..=63) || (s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
pub fn generated_password() -> io::Result<String> {
    const ABC: &[u8] = b"234679ACDEFGHJKLMNPRTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let mut rng = std::fs::File::open("/dev/urandom")?;
    let mut pw = String::with_capacity(12);
    while pw.len() < 12 {
        let mut buf = [0; 16];
        rng.read_exact(&mut buf)?;
        for b in buf {
            let n = b as usize;
            if n < 256 - (256 % ABC.len()) {
                pw.push(ABC[n % ABC.len()] as char);
                if pw.len() == 12 {
                    break;
                }
            }
        }
    }
    Ok(pw)
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Security {
    None,
    StaticWep,
    DynamicWep,
    Leap,
    WpaPsk,
    WpaEap,
    Wpa2Psk,
    Wpa2Eap,
    Sae,
    SuiteB192,
    Owe,
}
impl Security {
    pub fn enterprise(self) -> bool {
        matches!(
            self,
            Self::DynamicWep | Self::Leap | Self::WpaEap | Self::Wpa2Eap | Self::SuiteB192
        )
    }
    pub fn needs_password(self) -> bool {
        matches!(
            self,
            Self::StaticWep | Self::WpaPsk | Self::Wpa2Psk | Self::Sae
        )
    }
    pub fn label(self) -> String {
        super::translation::tr(match self {
            Self::None => "Insecure",
            Self::StaticWep => "WEP",
            Self::DynamicWep => "Dynamic WEP",
            Self::Leap => "LEAP",
            Self::WpaPsk => "WPA-PSK",
            Self::WpaEap => "WPA-EAP",
            Self::Wpa2Psk => "WPA2-PSK",
            Self::Wpa2Eap => "WPA2-EAP",
            Self::Sae => "WPA3-SAE",
            Self::SuiteB192 => "WPA3-EAP-Suite-B-192",
            Self::Owe => "OWE",
        })
    }
}
pub fn security(caps: u32, flags: u32, wpa: u32, rsn: u32, mode: u32) -> Security {
    use Security::*;
    let adhoc = mode == 1;
    let privacy = flags & 1 != 0;
    let ccm = rsn & caps & 8 != 0;
    let both = |v: u32| caps & v & 15 != 0 && caps & (v >> 4) & 15 != 0;
    let wpa_ok = !adhoc && caps & 16 != 0;
    let rsn_ok = !adhoc && caps & 32 != 0;
    for (found, ty) in [
        (rsn_ok && rsn & 0x2000 != 0, SuiteB192),
        (rsn_ok && rsn & 0x400 != 0 && ccm, Sae),
        (rsn_ok && rsn & 0x200 != 0 && both(rsn), Wpa2Eap),
        (
            rsn_ok && rsn & 0x100 != 0 && rsn & caps & 12 != 0
                || adhoc && caps & 32 != 0 && caps & 0x2000 != 0 && ccm,
            Wpa2Psk,
        ),
        (wpa_ok && wpa & 0x200 != 0 && both(wpa), WpaEap),
        (wpa_ok && wpa & 0x100 != 0 && wpa & caps & 12 != 0, WpaPsk),
        (
            privacy && (wpa | rsn == 0 || caps & ((wpa | rsn) >> 4) & 3 != 0),
            StaticWep,
        ),
        (
            !adhoc && rsn == 0 && privacy && (wpa == 0 || wpa & 0x200 != 0 && both(wpa)),
            DynamicWep,
        ),
        (rsn_ok && rsn & 0x1800 != 0, Owe),
        (!privacy && wpa | rsn == 0, None),
        // A device reporting no usable capabilities still shows the advertised security.
        (rsn & 0x2000 != 0, SuiteB192),
        (rsn & 0x400 != 0, Sae),
        (rsn & 0x200 != 0, Wpa2Eap),
        (rsn & 0x100 != 0, Wpa2Psk),
        (wpa & 0x200 != 0, WpaEap),
        (wpa & 0x100 != 0, WpaPsk),
        (rsn & 0x1800 != 0, Owe),
        (privacy, StaticWep),
    ] {
        if found {
            return ty;
        }
    }
    None
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standard {
    Unknown,
    B,
    A,
    G,
    Wifi4,
    Wifi5,
    Wifi6,
    Wifi6E,
    Wifi7,
}
impl Standard {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wifi7 => "Wi-Fi 7 (802.11be)",
            Self::Wifi6E => "Wi-Fi 6E (802.11ax)",
            Self::Wifi6 => "Wi-Fi 6 (802.11ax)",
            Self::Wifi5 => "Wi-Fi 5 (802.11ac)",
            Self::Wifi4 => "Wi-Fi 4 (802.11n)",
            Self::G => "802.11g",
            Self::A => "802.11a",
            Self::B => "802.11b",
            Self::Unknown => "",
        }
    }
}
pub fn standard(mut ies: &[u8], mhz: u32) -> Standard {
    use Standard::*;
    let (mut eht, mut he, mut vht, mut ht, mut erp, mut ofdm, mut rate) =
        (false, false, false, false, false, false, false);
    while ies.len() >= 2 {
        let n = ies[1] as usize;
        let Some(data) = ies.get(2..2 + n) else { break };
        match ies[0] {
            255 => match data.first() {
                Some(106 | 108) => eht = true,
                Some(35 | 36) => he = true,
                _ => {}
            },
            191 | 192 => vht = true,
            45 | 61 => ht = true,
            42 => erp = true,
            1 | 50 => {
                for v in data {
                    let v = v & 0x7f;
                    rate |= (1..=108).contains(&v);
                    ofdm |= matches!(v, 12 | 18 | 24 | 36 | 48 | 72 | 96 | 108)
                }
            }
            _ => {}
        }
        ies = &ies[n + 2..]
    }
    if eht {
        Wifi7
    } else if he && (5925..=7125).contains(&mhz) {
        Wifi6E
    } else if he {
        Wifi6
    } else if vht {
        Wifi5
    } else if ht {
        Wifi4
    } else if (4900..5925).contains(&mhz) && rate {
        A
    } else if (2400..2500).contains(&mhz) && (erp || ofdm) {
        G
    } else if (2400..2500).contains(&mhz) && rate {
        B
    } else {
        Unknown
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ssids() {
        assert_eq!(ssid_label(&[0xd6, 0xd0, 0xce, 0xc4], "zh_CN.UTF-8"), "中文");
        assert!(ssid_hidden(&[0, 0]));
        assert!(ssid_hidden(b" "));
        assert!(!ssid_hidden(b"  "));
        assert_eq!(ssid_label(b"Lab\0", ""), "Lab");
        assert_eq!(ssid_label(b"a\nb", ""), "a�b");
        assert_eq!(ssid_label(b"\xe9t\xe9", "en_US"), "été");
        assert_eq!(ssid_bytes(&("a".repeat(31) + "中")).len(), 31);
    }
    #[test]
    fn security_flags() {
        for (c, f, w, r, e) in [
            (63, 0, 0, 0, Security::None),
            (63, 1, 0, 0, Security::StaticWep),
            (63, 1, 0, 0x188, Security::Wpa2Psk),
            (63, 1, 0, 0x588, Security::Sae),
            (63, 1, 0, 0x288, Security::Wpa2Eap),
            (63, 0, 0, 4096, Security::Owe),
            (63, 1, 0x144, 0, Security::WpaPsk),
            (0, 1, 0, 0x188, Security::Wpa2Psk),
        ] {
            assert_eq!(security(c, f, w, r, 2), e);
        }
    }
    #[test]
    fn secrets() {
        assert!(psk_valid("12345678"));
        assert!(!psk_valid("1234567"));
        assert!(psk_valid(&"a".repeat(64)));
        assert!(!psk_valid(&"g".repeat(64)));
        let a = generated_password().unwrap();
        assert_eq!(a.len(), 12);
        assert!(psk_valid(&a));
    }
    #[test]
    fn strength() {
        assert_eq!(strength_icon(0), "network-wireless-connected-00");
        assert_eq!(strength_step(33), 33);
        assert_eq!(strength_step(34), 66);
        assert_eq!(strength_step(90), 100);
    }
    #[test]
    fn standards() {
        assert_eq!(Standard::Wifi6E.label(), "Wi-Fi 6E (802.11ax)");
        assert_eq!(Standard::Unknown.label(), "");
        use Standard::*;
        for (v, f, s) in [
            (&[255u8, 2, 108, 0][..], 5180, Wifi7),
            (&[255, 2, 35, 0], 5180, Wifi6),
            (&[255, 2, 35, 0], 5955, Wifi6E),
            (&[191, 0], 5180, Wifi5),
            (&[45, 1, 0], 2412, Wifi4),
            (&[1, 1, 108], 2412, G),
            (&[1, 1, 108], 5180, A),
            (&[1, 1, 0x82], 2412, B),
            (&[1, 4, 0], 2412, Unknown),
        ] {
            assert_eq!(standard(v, f), s)
        }
    }
}

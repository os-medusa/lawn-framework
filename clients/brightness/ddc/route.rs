// SPDX-License-Identifier: BSD-3-Clause
use super::super::{BrightnessError as E, Result, read_attr, read_number};
use crate::display::PhysicalDisplay;
use lawn_toolkit::base::hash::{Algorithm, CryptographicHash};
use std::{
    fs::{self, File, Metadata},
    io::{ErrorKind, Read},
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) bus: u8,
    pub(super) edid: Vec<u8>,
    connector: PathBuf,
    connector_id: u32,
    connector_node: (u64, u64),
    adapter: PathBuf,
    adapter_node: (u64, u64),
    device_node: (u64, u64, u64),
}

fn identity(m: &Metadata) -> (u64, u64) {
    (m.dev(), m.ino())
}
fn canon(path: &Path) -> Result<PathBuf> {
    fs::canonicalize(path).map_err(|_| E::Unavailable)
}
fn stat(path: &Path) -> Result<Metadata> {
    fs::metadata(path).map_err(|_| E::Unavailable)
}
fn component_number(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 6
        && (s.len() == 1 || !s.starts_with('0'))
        && s.bytes().all(|b| b.is_ascii_digit())
}
fn connector<'a>(card: &str, name: &'a str) -> Result<&'a str> {
    // Foreign-renderer outputs carry a card prefix; normalize it only for
    // the independently selected device node. Never match suffixes across GPUs.
    let local = name
        .strip_prefix(card)
        .and_then(|tail| tail.strip_prefix('-'))
        .unwrap_or(name);
    if [
        "DP-", "HDMI-A-", "HDMI-B-", "DVI-D-", "DVI-I-", "DVI-A-", "VGA-",
    ]
    .iter()
    .any(|p| local.strip_prefix(p).is_some_and(component_number))
    {
        Ok(local)
    } else {
        Err(E::Unavailable)
    }
}
fn read_edid(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path.join("edid"))
        .map_err(|_| E::Unavailable)?
        .take(128 * 256 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| E::Unavailable)?;
    if bytes.len() < 128
        || bytes[..8] != [0, 255, 255, 255, 255, 255, 255, 0]
        || (usize::from(bytes[126]) + 1) * 128 != bytes.len()
        || bytes
            .chunks_exact(128)
            .any(|b| b.iter().copied().fold(0u8, u8::wrapping_add) != 0)
    {
        return Err(E::Malformed);
    }
    Ok(bytes)
}
// DisplayConfig's native_discovery uses display::edid::parse_edid; its key
// hashes the identifying fields, *not* the complete EDID. Retain the entire
// verified blob in Target as separate evidence of replacement.
fn edid_key(bytes: &[u8]) -> String {
    let mut id = bytes[8..16].to_vec();
    for d in bytes[54..126].chunks_exact(18) {
        if d[..4] == [0, 0, 0, 0xff] {
            let space = |&b: &u8| matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
            let digits = &d[5..18];
            let a = digits
                .iter()
                .position(|b| !space(b))
                .unwrap_or(digits.len());
            let b = digits.iter().rposition(|b| !space(b)).map_or(a, |n| n + 1);
            id.extend_from_slice(&digits[a..b]);
        }
    }
    CryptographicHash::hash_hex(id, Algorithm::Sha256)
}

fn dev_number(text: &str, m: &Metadata) -> bool {
    text == format!("{}:{}", libc::major(m.rdev()), libc::minor(m.rdev()))
        && m.file_type().is_char_device()
}

pub(super) fn target(p: &PhysicalDisplay) -> Result<Target> {
    let card = p
        .device_path
        .strip_prefix("/dev/dri/")
        .ok_or(E::Unavailable)?;
    if !card.strip_prefix("card").is_some_and(component_number) {
        return Err(E::Unavailable);
    }
    let name = connector(card, &p.connector_name)?;
    // MST has a separate physical port route; don't attribute a shared or
    // unresolved branch to the parent. No match by EDID alone, make or model.
    if p.base_connector_key != name
        || !p
            .path_topology
            .iter()
            .map(String::as_str)
            .eq(name.split('-'))
    {
        return Err(E::Unavailable);
    }
    let class = Path::new("/sys/class/drm");
    let card_path = canon(&class.join(card))?;
    if !card_path.starts_with("/sys/devices") {
        return Err(E::Malformed);
    }
    let card_meta = fs::symlink_metadata(&p.device_path).map_err(|_| E::Unavailable)?;
    if !dev_number(&read_attr(&card_path, "dev")?, &card_meta) {
        return Err(E::Stale);
    }
    let gpu = canon(&card_path.join("device"))?;
    if !gpu.starts_with("/sys/devices") || Path::new(&p.port_key) != gpu.join(name) {
        return Err(E::Stale);
    }
    let class_name = format!("{card}-{name}");
    let connector = canon(&class.join(&class_name))?;
    if connector != card_path.join(&class_name) || read_attr(&connector, "status")? != "connected" {
        return Err(E::Stale);
    }
    let edid = read_edid(&connector)?;
    if edid_key(&edid) != p.edid_key {
        return Err(E::Stale);
    }
    let connector_id = read_number(&connector, "connector_id")?;
    if connector_id == 0 {
        return Err(E::Malformed);
    }
    let adapter = canon(&connector.join("ddc"))?;
    if !adapter.starts_with("/sys/devices") {
        return Err(E::Malformed);
    }
    let bus_name = adapter
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(E::Malformed)?;
    let bus = bus_name
        .strip_prefix("i2c-")
        .filter(|v| component_number(v))
        .and_then(|v| v.parse::<u8>().ok())
        .filter(|n| *n < 255)
        .ok_or(E::Unavailable)?;
    let i2c_class = Path::new("/sys/class/i2c-dev").join(bus_name);
    if canon(&i2c_class.join("device"))? != adapter
        || canon(&Path::new("/sys/bus/i2c/devices").join(bus_name))? != adapter
    {
        return Err(E::Stale);
    }
    let device =
        fs::symlink_metadata(Path::new("/dev").join(bus_name)).map_err(|_| E::Unavailable)?;
    if !dev_number(&read_attr(&i2c_class, "dev")?, &device) {
        return Err(E::Malformed);
    }
    // Only inspect kernel route metadata on other DRM objects. Never query
    // another monitor's EDID/VCP or decide from enumeration order.
    for entry in fs::read_dir(class).map_err(|_| E::Unavailable)? {
        let entry = entry.map_err(|_| E::Unavailable)?;
        if entry.file_name() == class_name.as_str() {
            continue;
        }
        let link = entry.path().join("ddc");
        match fs::symlink_metadata(&link) {
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(_) => return Err(E::Unavailable),
            Ok(_) if canon(&link)? == adapter => return Err(E::Ambiguous),
            Ok(_) => (),
        }
    }
    Ok(Target {
        bus,
        edid,
        connector_id,
        connector_node: identity(&stat(&connector)?),
        connector,
        adapter_node: identity(&stat(&adapter)?),
        adapter,
        device_node: (device.dev(), device.ino(), device.rdev()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connector_is_bound_to_one_card_and_direct_port() {
        assert_eq!(connector("card2", "card2-HDMI-A-1"), Ok("HDMI-A-1"));
        assert_eq!(connector("card0", "DP-2"), Ok("DP-2"));
        for value in [
            "card1-HDMI-A-1",
            "card2-../DP-1",
            "card2-eDP-1",
            "DP-2-3",
            "HDMI-A-01",
        ] {
            assert!(connector("card2", value).is_err());
        }
    }
}

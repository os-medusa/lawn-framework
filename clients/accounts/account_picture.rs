// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use std::path::{Path, PathBuf};
pub const PRESET_DIRECTORY: &str = "/usr/share/cutefish/avatars";
pub fn preset_pictures(dir: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                paths.push(path)
            }
        }
    }
    paths.sort();
    paths
}
pub fn random_preset_picture(dir: &Path) -> Option<PathBuf> {
    use std::io::Read;
    let items = preset_pictures(dir);
    let len = items.len() as u64;
    if len == 0 {
        return None;
    }
    // Sample uniformly, also when the number of pictures is not a power of two.
    let threshold = len.wrapping_neg() % len;
    let mut random = std::fs::File::open("/dev/urandom").ok()?;
    loop {
        let mut b = [0; 8];
        random.read_exact(&mut b).ok()?;
        let n = u64::from_ne_bytes(b);
        if n >= threshold {
            return Some(items[(n % len) as usize].clone());
        }
    }
}
pub fn picture_color(name: &str) -> u32 {
    const COLORS: [u32; 8] = [
        0xC4899B, 0x8C86B4, 0x5F9EA3, 0x86AE6E, 0xE2A04F, 0xC9714A, 0x6C87B3, 0x8E6E99,
    ];
    let h = name.bytes().fold(2166136261u32, |h, c| {
        (h ^ u32::from(c)).wrapping_mul(16777619)
    });
    COLORS[h as usize % COLORS.len()]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets() {
        let dir = tempfile::tempdir().unwrap();
        assert!(random_preset_picture(dir.path()).is_none());
        let a = dir.path().join("a");
        let z = dir.path().join("z");
        std::fs::write(&z, "").unwrap();
        std::fs::write(&a, "").unwrap();
        std::fs::create_dir(dir.path().join("ignore")).unwrap();
        let expected = vec![a, z];
        assert_eq!(preset_pictures(dir.path()), expected);
        assert!(expected.contains(&random_preset_picture(dir.path()).unwrap()));
        assert_eq!(picture_color(""), 0xc9714a);
        assert_eq!(picture_color("daniil"), picture_color("daniil"));
    }
}

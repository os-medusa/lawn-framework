// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! MIME detection and aliases remain owned by Lawn Toolkit; only the framework's
//! localized shared-mime-info descriptions are implemented here.
use lawn_toolkit::base::{locale::Locale, paths};
pub use lawn_toolkit::base::{
    mime_database::{canonical_name, inherits},
    mime_detection::{icon_name, type_for_data, type_for_file, type_for_file_name},
};
use std::{
    collections::HashMap,
    path::{Component, PathBuf},
    sync::{Mutex, OnceLock},
};
pub fn description_for(kind: &str, locale: &str, dirs: &[PathBuf]) -> String {
    let mut parts = std::path::Path::new(kind).components();
    if !matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(Component::Normal(_)), Some(Component::Normal(_)), None)
    ) {
        return kind.into();
    }
    let lang = if locale == "C" { "en_US" } else { locale };
    let base = lang.split(['_', '-']).next().unwrap_or(lang);
    for p in dirs {
        let Ok(xml) = std::fs::read_to_string(p.join(format!("{kind}.xml"))) else {
            continue;
        };
        let Ok(doc) = roxmltree::Document::parse(&xml) else {
            break;
        };
        for want in [Some(lang), Some(base), None] {
            if let Some(s) = doc
                .descendants()
                .filter(|n| n.has_tag_name("comment"))
                .find_map(|n| {
                    if n.attribute(("http://www.w3.org/XML/1998/namespace", "lang")) == want {
                        n.text().filter(|s| !s.is_empty())
                    } else {
                        None
                    }
                })
            {
                return s.into();
            }
        }
        break;
    }
    kind.into()
}
pub fn description(kind: &str) -> String {
    static CACHE: OnceLock<Mutex<HashMap<(String, String), String>>> = OnceLock::new();
    let l = Locale::system().name();
    let c = CACHE.get_or_init(Default::default);
    let key = (l.clone(), kind.into());
    if let Some(v) = c.lock().unwrap().get(&key) {
        return v.clone();
    }
    let dirs = std::iter::once(paths::data_home().to_owned())
        .chain(paths::data_directories())
        .map(|p| p.join("mime"))
        .collect::<Vec<_>>();
    let s = description_for(kind, &l, &dirs);
    c.lock().unwrap().insert(key, s.clone());
    s
}

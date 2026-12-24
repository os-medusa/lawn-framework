// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! Deliver D-Bus worker callbacks on the caller's Lawn event loop without sending
//! the toolkit's single-threaded signals or a user callback across threads.
pub(crate) use lawn_framework_common::delivery::{Address, Registration};
use lawn_toolkit::base::dbus_types::{Variant, VariantMap};

pub(crate) fn value<T: TryFrom<Variant>>(map: &VariantMap, key: &str) -> Option<T> {
    T::try_from(map.get(key)?.try_clone().ok()?).ok()
}
pub(crate) fn string_variant(s: &str) -> Variant {
    lawn_toolkit::base::dbus::zvariant::Str::from(s.to_owned()).into()
}

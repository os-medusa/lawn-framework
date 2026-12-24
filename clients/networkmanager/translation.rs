// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Only human-readable text uses gettext. D-Bus names, field keys and stored enum values never do.
pub(super) fn tr(key: &str) -> String {
    if key.is_empty() {
        String::new()
    } else {
        lawn_framework_common::tr(key)
    }
}
pub(super) fn format(key: &str, args: &[(&str, &str)]) -> String {
    lawn_toolkit::base::i18n::format(&tr(key), args)
}
pub(super) fn choice(key: &str) -> String {
    if let Some(number) = key.strip_prefix("DH group ")
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        format("DH group {number}", &[("number", number)])
    } else {
        tr(key)
    }
}

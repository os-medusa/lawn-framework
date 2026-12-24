// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! From common/framework_i18n.h. Bind our own catalog without changing the
//! application's active domain; gettext and locale state belong to Lawn Toolkit.
pub mod delivery;

use lawn_toolkit::base::i18n;
use std::sync::Once;

pub const TRANSLATION_DOMAIN: &str = "cutefish-framework";

pub fn translation_domain() -> &'static str {
    static BIND: Once = Once::new();
    BIND.call_once(|| {
        i18n::bind_domain(TRANSLATION_DOMAIN);
    });
    TRANSLATION_DOMAIN
}

pub fn tr(text: &str) -> String {
    i18n::dtr(translation_domain(), text)
}

pub fn trc(context: &str, text: &str) -> String {
    i18n::dtrc(translation_domain(), context, text)
}

pub fn trn(singular: &str, plural: &str, n: u64) -> String {
    i18n::dtrn(translation_domain(), singular, plural, n)
}

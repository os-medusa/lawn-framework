// SPDX-License-Identifier: BSD-3-Clause
//! The wrapper must not select this library's domain as the default for the
//! rest of the process. Each integration test binary has its own gettext state.
use lawn_framework_common::{tr, translation_domain, trc, trn};

#[test]
fn binds_lazily_without_switching_the_application_domain() {
    use std::ffi::{CStr, c_char};
    unsafe extern "C" {
        fn textdomain(domain: *const c_char) -> *mut c_char;
    }
    let domain = c"lawn-framework-isolated-test-app";
    // glibc copies the name. No other test in this binary sets textdomain.
    assert!(!unsafe { textdomain(domain.as_ptr()) }.is_null());
    assert_eq!(translation_domain(), "cutefish-framework");
    assert_eq!(
        tr("untranslated framework test key"),
        "untranslated framework test key"
    );
    assert_eq!(
        trc("unknown-context", "untranslated key"),
        "untranslated key"
    );
    assert_eq!(trn("{n} test item", "{n} test items", 1), "1 test item");
    assert_eq!(trn("{n} test item", "{n} test items", 3), "3 test items");
    let current = unsafe { textdomain(std::ptr::null()) };
    assert!(!current.is_null());
    assert_eq!(unsafe { CStr::from_ptr(current) }, domain);
}

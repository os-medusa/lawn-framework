// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use std::{fs, path::Path, process::Command};

#[test]
fn russian_vpn_form_and_errors_use_the_original_catalog() {
    const CHILD: &str = "LAWN_NM_TEST_CATALOG_ROOT";
    if let Some(root) = std::env::var_os(CHILD) {
        // This subprocess only runs this test and no other thread uses C locale.
        assert!(!unsafe { libc::setlocale(libc::LC_ALL, c"".as_ptr()) }.is_null());
        let domain = lawn_framework_common::translation_domain();
        assert!(lawn_toolkit::base::i18n::bind_domain_at(
            domain,
            Path::new(&root)
        ));
        let fields = super::schema::form_fields("openvpn", &Default::default());
        let field = fields.iter().find(|v| v.field.key == "remote").unwrap();
        assert_eq!(field.label, "Сервер");
        assert_eq!(field.field.key, "remote");
        let signin = fields
            .iter()
            .find(|v| v.field.key == "connection-type")
            .unwrap();
        assert_eq!(signin.label, "Способ входа");
        assert!(signin.choices.iter().any(|(value, _)| value == "password"));
        assert_eq!(
            super::vpn::failure_message(10).unwrap(),
            "Не удалось войти. Проверьте имя пользователя и пароль."
        );
        let e = super::schema::apply(
            "openvpn",
            &Default::default(),
            &Default::default(),
            &Default::default(),
            false,
            &Default::default(),
            &Default::default(),
        )
        .unwrap_err();
        assert_eq!(e, "Укажите сервер.");
        assert_eq!(
            super::translation::format(
                "Install {package} to use this VPN.",
                &[("package", "network-manager-openvpn")]
            ),
            "Чтобы использовать эту VPN, установите network-manager-openvpn."
        );
        return;
    }
    use rspolib::AsBytes;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("ru/LC_MESSAGES");
    fs::create_dir_all(&out).unwrap();
    let original = rspolib::pofile(include_str!("../../po/ru.po")).unwrap();
    fs::write(out.join("cutefish-framework.mo"), original.as_bytes_le()).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap());
    // On minimalist GNU/Linux hosts use their stock UTF-8 locale data under a
    // non-C test name; GNU gettext otherwise ignores LANGUAGE in C locales.
    let locales = Command::new("locale").arg("-a").output().unwrap();
    let locale = String::from_utf8_lossy(&locales.stdout)
        .lines()
        .find(|s| !s.starts_with("C.") && (s.ends_with(".utf8") || s.ends_with(".UTF-8")))
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let original = ["/usr/lib/locale/C.utf8", "/usr/lib/locale/C.UTF-8"]
                .into_iter()
                .find(|x| Path::new(x).is_dir())
                .expect("an installed GNU UTF-8 locale");
            std::os::unix::fs::symlink(original, tmp.path().join("en_US.UTF-8")).unwrap();
            child.env("LOCPATH", tmp.path());
            "en_US.UTF-8".into()
        });
    let output = child
        .args([
            "--exact",
            "networkmanager::translation_tests::russian_vpn_form_and_errors_use_the_original_catalog",
            "--test-threads=1",
        ])
        .env(CHILD, tmp.path())
        .env("LC_ALL", locale)
        .env("LANGUAGE", "ru")
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

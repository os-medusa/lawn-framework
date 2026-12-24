// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

mod support;
use lawn_clients::appearance::*;
use lawn_toolkit::base::event_loop::EventLoop;
use std::{cell::RefCell, rc::Rc};
use support::{peer::ServiceBus as Bus, pump};
use zbus::{interface, object_server::SignalEmitter};
struct AppearanceService {
    dark: bool,
    fixed: String,
}
#[interface(name = "org.cutefish.Services.Appearance")]
impl AppearanceService {
    #[zbus(property, name = "isDarkMode")]
    fn dark(&self) -> bool {
        self.dark
    }
    #[zbus(property, name = "systemFixedFont")]
    fn fixed(&self) -> &str {
        &self.fixed
    }
    #[zbus(name = "setDarkMode")]
    async fn set_dark_mode(
        &mut self,
        b: bool,
        #[zbus(signal_emitter)] em: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.dark = b;
        Self::announce(&em).await?;
        Ok(())
    }
    #[zbus(signal, name = "darkModeChanged")]
    async fn announce(em: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(name = "setSystemFixedFont")]
    fn fixed_font(&mut self, name: String) {
        self.fixed = name;
    }
    #[zbus(name = "wallpaperFolderImages")]
    fn images(&self, folder: &str) -> Vec<String> {
        vec![format!("{folder}/test.png")]
    }
}
#[test]
fn appearance_snapshot_signal_and_no_signal_property() {
    let ev = EventLoop::new().unwrap();
    let m = Appearance::new(&ev, None);
    assert!(!m.is_available());
    assert!(m.continuous_corners());
    assert_eq!(m.cursor_size(), 24);
    let b = Bus::new();
    let svc = b.serve(
        PATH,
        SERVICE,
        AppearanceService {
            dark: false,
            fixed: "Mono".into(),
        },
    );
    let m = Appearance::new(&ev, Some(b.connect()));
    assert!(m.is_available());
    assert_eq!(m.fixed_font_family(), "Mono");
    assert!(!m.dark_mode());
    m.set_dark_mode(true);
    pump(&ev, || m.dark_mode());
    m.set_fixed_font_family("");
    assert_eq!(m.fixed_font_family(), "Mono");
    m.set_fixed_font_family("Some Mono");
    assert_eq!(m.fixed_font_family(), "Some Mono");
    let folder = Rc::new(RefCell::new(String::new()));
    let f = folder.clone();
    let _s = m.wallpaper_folder_images_changed.connect(move |v| {
        f.replace(v);
    });
    async_io::block_on(svc.emit_signal(
        PATH,
        INTERFACE,
        "wallpaperFolderImagesChanged",
        &("album",),
    ))
    .unwrap();
    pump(&ev, || *folder.borrow() == "album");
    assert_eq!(m.wallpaper_folder_images("album"), ["album/test.png"]);
    assert!(m.wallpaper_folder_images("").is_empty());
}

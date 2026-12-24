// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use crate::delivery::{Registration, string_variant, value};
use lawn_toolkit::base::{
    dbus::{Connection, Proxy, Slot},
    dbus_types::{VariantMap, argument},
    event_loop::EventLoop,
    signal::Signal,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
pub const SERVICE: &str = "org.cutefish.Services";
pub const PATH: &str = "/org/cutefish/Services/Appearance";
pub const INTERFACE: &str = "org.cutefish.Services.Appearance";
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DarkModeSchedule {
    Never = 0,
    SunsetToSunrise = 1,
}
const RELOAD_SIGNALS: [&str; 16] = [
    "darkModeChanged",
    "darkModeScheduleChanged",
    "wallpaperChanged",
    "userWallpapersChanged",
    "wallpaperFoldersChanged",
    "continuousCornersChanged",
    "reduceTransparencyChanged",
    "coloredWindowControlsChanged",
    "accentColorChanged",
    "backgroundTypeChanged",
    "backgroundColorChanged",
    "cursorThemeChanged",
    "cursorSizeChanged",
    "iconThemeChanged",
    "systemFontPointSizeChanged",
    "systemFontChanged",
];
pub struct Appearance {
    service: Proxy,
    dispatch: Registration<Self>,
    watch: RefCell<Vec<Slot>>,
    load: RefCell<Slot>,
    version: Cell<u64>,
    available: Cell<bool>,
    props: RefCell<VariantMap>,
    pub changed: Signal<()>,
    pub wallpaper_folder_images_changed: Signal<String>,
}
impl Appearance {
    pub fn session(ev: &EventLoop) -> Rc<Self> {
        Self::new(ev, Connection::session().ok())
    }
    pub fn new(ev: &EventLoop, bus: Option<Connection>) -> Rc<Self> {
        let m = Rc::new_cyclic(|w| Self {
            service: Proxy::new(bus.clone(), SERVICE, PATH, INTERFACE),
            dispatch: Registration::new(ev, w.clone()),
            watch: Default::default(),
            load: Default::default(),
            version: Default::default(),
            available: Default::default(),
            props: Default::default(),
            changed: Default::default(),
            wallpaper_folder_images_changed: Default::default(),
        });
        if let Some(bus) = bus {
            if let Ok(props) = async_io::block_on(m.service.get_all()) {
                m.props.replace(props);
                m.available.set(true)
            }
            for member in RELOAD_SIGNALS {
                let to = m.dispatch.address();
                if let Ok(slot) = async_io::block_on(
                    m.service
                        .on_signal(member, move |_| to.post(|m| m.reload())),
                ) {
                    m.watch.borrow_mut().push(slot)
                }
            }
            let to = m.dispatch.address();
            if let Ok(slot) = async_io::block_on(m.service.on_signal(
                "wallpaperFolderImagesChanged",
                move |msg| {
                    let folder = argument::<String>(&msg, 0)
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    to.post(move |m| m.wallpaper_folder_images_changed.emit(folder));
                },
            )) {
                m.watch.borrow_mut().push(slot)
            }
            let to = m.dispatch.address();
            if let Ok(slot) = async_io::block_on(bus.watch_name(SERVICE, move |owner| {
                let up = !owner.is_empty();
                to.post(move |m| {
                    if up {
                        m.reload()
                    } else {
                        m.version.set(m.version.get().wrapping_add(1));
                        m.load.borrow_mut().reset();
                        if m.available.replace(false) {
                            m.props.borrow_mut().clear();
                            m.changed.emit(())
                        }
                    }
                });
            })) {
                m.watch.borrow_mut().push(slot)
            }
        }
        m
    }
    fn reload(&self) {
        let to = self.dispatch.address();
        let seq = self.version.get().wrapping_add(1);
        self.version.set(seq);
        *self.load.borrow_mut() = self.service.get_all_async(move |r| {
            to.post(move |m| {
                if m.version.get() == seq
                    && let Ok(p) = r
                {
                    m.props.replace(p);
                    m.available.set(true);
                    m.changed.emit(())
                }
            })
        });
    }
    pub fn is_available(&self) -> bool {
        self.available.get()
    }
    pub fn dark_mode(&self) -> bool {
        value(&self.props.borrow(), "isDarkMode").unwrap_or(false)
    }
    pub fn set_dark_mode(&self, v: bool) {
        let _ = async_io::block_on(self.service.send("setDarkMode", &(v,)));
    }
    pub fn dark_mode_schedule(&self) -> i32 {
        value(&self.props.borrow(), "darkModeSchedule").unwrap_or(0)
    }
    pub fn set_dark_mode_schedule(&self, v: i32) {
        let _ = async_io::block_on(self.service.send("setDarkModeSchedule", &(v,)));
    }
    pub fn continuous_corners(&self) -> bool {
        value(&self.props.borrow(), "continuousCorners").unwrap_or(true)
    }
    pub fn set_continuous_corners(&self, v: bool) {
        let _ = async_io::block_on(self.service.send("setContinuousCorners", &(v,)));
    }
    pub fn reduce_transparency(&self) -> bool {
        value(&self.props.borrow(), "reduceTransparency").unwrap_or(false)
    }
    pub fn set_reduce_transparency(&self, v: bool) {
        let _ = async_io::block_on(self.service.send("setReduceTransparency", &(v,)));
    }
    pub fn colored_window_controls(&self) -> bool {
        value(&self.props.borrow(), "coloredWindowControls").unwrap_or(false)
    }
    pub fn set_colored_window_controls(&self, v: bool) {
        let _ = async_io::block_on(self.service.send("setColoredWindowControls", &(v,)));
    }
    pub fn accent_color(&self) -> i32 {
        value(&self.props.borrow(), "accentColor").unwrap_or(0)
    }
    pub fn set_accent_color(&self, v: i32) {
        let _ = async_io::block_on(self.service.send("setAccentColor", &(v,)));
    }
    pub fn font_point_size(&self) -> f64 {
        value(&self.props.borrow(), "systemFontPointSize").unwrap_or(0.0)
    }
    pub fn set_font_point_size(&self, v: f64) {
        let _ = async_io::block_on(self.service.send("setSystemFontPointSize", &(v,)));
    }
    pub fn font_family(&self) -> String {
        value(&self.props.borrow(), "systemFont").unwrap_or_default()
    }
    pub fn set_font_family(&self, v: &str) {
        if v.is_empty() {
            return;
        }
        let _ = async_io::block_on(self.service.send("setSystemFont", &(v,)));
    }
    pub fn fixed_font_family(&self) -> String {
        value(&self.props.borrow(), "systemFixedFont").unwrap_or_default()
    }
    pub fn set_fixed_font_family(&self, v: &str) {
        if v.is_empty() {
            return;
        }
        let _ = async_io::block_on(self.service.send("setSystemFixedFont", &(v,)));
        self.props
            .borrow_mut()
            .insert("systemFixedFont".into(), string_variant(v));
        self.changed.emit(())
    }
    pub fn icon_theme(&self) -> String {
        value(&self.props.borrow(), "iconTheme").unwrap_or_default()
    }
    pub fn set_icon_theme(&self, v: &str) {
        if v.is_empty() {
            return;
        }
        let _ = async_io::block_on(self.service.send("setIconTheme", &(v,)));
    }
    pub fn cursor_theme(&self) -> String {
        value(&self.props.borrow(), "cursorTheme").unwrap_or_default()
    }
    pub fn set_cursor_theme(&self, v: &str) {
        if v.is_empty() {
            return;
        }
        let _ = async_io::block_on(self.service.send("setCursorTheme", &(v,)));
    }
    pub fn cursor_size(&self) -> i32 {
        value(&self.props.borrow(), "cursorSize").unwrap_or(24)
    }
    pub fn set_cursor_size(&self, v: i32) {
        let _ = async_io::block_on(self.service.send("setCursorSize", &(v,)));
    }
    pub fn wallpaper(&self) -> String {
        value(&self.props.borrow(), "wallpaper").unwrap_or_default()
    }
    pub fn set_wallpaper(&self, v: &str) {
        if v.is_empty() {
            return;
        }
        let _ = async_io::block_on(self.service.send("setWallpaper", &(v,)));
    }
    pub fn user_wallpapers(&self) -> Vec<String> {
        value(&self.props.borrow(), "userWallpapers").unwrap_or_default()
    }
    pub fn wallpaper_folders(&self) -> Vec<String> {
        value(&self.props.borrow(), "wallpaperFolders").unwrap_or_default()
    }
    pub fn background_type(&self) -> i32 {
        value(&self.props.borrow(), "backgroundType").unwrap_or(0)
    }
    pub fn set_background_type(&self, v: i32) {
        let _ = async_io::block_on(self.service.send("setBackgroundType", &(v,)));
    }
    pub fn background_color(&self) -> String {
        value(&self.props.borrow(), "backgroundColor").unwrap_or_default()
    }
    pub fn set_background_color(&self, v: &str) {
        let _ = async_io::block_on(self.service.send("setBackgroundColor", &(v,)));
    }
    pub fn set_font_rendering(&self, antialias: bool, hint_style: &str) {
        let _ = async_io::block_on(
            self.service
                .send("setFontRendering", &(antialias, hint_style)),
        );
    }
    pub fn wallpaper_folder_images(&self, folder: &str) -> Vec<String> {
        if folder.is_empty() || !self.is_available() {
            return vec![];
        }
        self.service
            .call_blocking("wallpaperFolderImages", &(folder,))
            .unwrap_or_default()
    }
    pub fn add_wallpaper_folder(&self, path: &str) {
        if !path.is_empty() {
            let _ = async_io::block_on(self.service.send("addWallpaperFolder", &(path,)));
        }
    }
    pub fn remove_user_wallpaper(&self, path: &str) {
        if !path.is_empty() {
            let _ = async_io::block_on(self.service.send("removeUserWallpaper", &(path,)));
        }
    }
    pub fn remove_wallpaper_folder(&self, path: &str) {
        if !path.is_empty() {
            let _ = async_io::block_on(self.service.send("removeWallpaperFolder", &(path,)));
        }
    }
}

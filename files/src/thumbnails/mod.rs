// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Files thumbnail routing. Lawn Toolkit remains the sole PNG/MD5 cache owner.
//! External renderers never seed incorrect native image failure markers.
mod descriptors;
use descriptors::Handlers;
use lawn_toolkit::{
    base::{application_bundle as bundle, geometry::Size, mime_database, mime_detection, paths},
    ui::{
        bitmap::{Bitmap, Scaling, scaled_size},
        thumbnail_cache::{self as cache, ThumbnailCache as Native},
    },
};
use std::path::{Path, PathBuf};
fn canonical(m: &str) -> &str {
    mime_database::canonical_name(m).unwrap_or(m)
}
fn readable(m: &str) -> bool {
    matches!(
        m,
        "image/png"
            | "image/jpeg"
            | "image/bmp"
            | "image/vnd.microsoft.icon"
            | "image/vnd.wap.wbmp"
            | "image/webp"
            | "image/tiff"
            | "image/heif"
            | "image/avif"
            | "image/jxl"
            | "image/svg+xml"
    )
}
fn font(m: &str) -> bool {
    matches!(m, "font/ttf" | "font/otf" | "font/collection")
}
pub struct Thumbnail {
    pub image: Bitmap<'static>,
    pub path: Option<PathBuf>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheOnlyLookupUnavailable;
/// Supply the toolkit's native glyph renderer from a frontend that already
/// owns a PlatformTextSystem. The headless file library never opens a window.
pub type GlyphRenderer = dyn Fn(&Path, i32, &str, f64, lawn_toolkit::ui::geometry::Color) -> Bitmap<'static>
    + Send
    + Sync;
pub struct ThumbnailCache {
    glyphs: Option<std::sync::Arc<GlyphRenderer>>,
    native: Native,
    handlers: Handlers,
}
impl Default for ThumbnailCache {
    fn default() -> Self {
        let home = std::env::var_os("XDG_DATA_HOME")
            .filter(|p| Path::new(p).is_absolute())
            .map(PathBuf::from)
            .unwrap_or_else(paths::data_home);
        let data = std::env::var_os("XDG_DATA_DIRS")
            .filter(|s| !s.is_empty())
            .map(|s| {
                std::env::split_paths(&s)
                    .filter(|p| p.is_absolute())
                    .collect()
            })
            .unwrap_or_else(paths::data_directories);
        Self::with_roots(
            Native::default(),
            std::iter::once(home)
                .chain(data)
                .map(|d| d.join("thumbnailers"))
                .collect(),
        )
    }
}
impl ThumbnailCache {
    /// Construct with explicit private cache and ordered XDG descriptor directories.
    pub fn with_roots(native: Native, descriptor_dirs: Vec<PathBuf>) -> Self {
        Self {
            glyphs: None,
            native,
            handlers: Handlers::new(descriptor_dirs),
        }
    }
    pub fn with_font_renderer(mut self, glyphs: std::sync::Arc<GlyphRenderer>) -> Self {
        self.glyphs = Some(glyphs);
        self
    }
    pub fn can_thumbnail(&self, mime: &str) -> bool {
        let m = canonical(mime);
        readable(m)
            || (font(m) && (self.glyphs.is_some() || cfg!(feature = "font-previews")))
            || self.handlers.command(m).is_some()
    }
    /// The C++ fast predicate checks only whether a plausible cache file
    /// exists. It does not validate PNG metadata or mean the pixels are fresh.
    /// Names/flavors come solely from the toolkit, not a second cache.
    pub fn has_cached_thumbnail(&self, path: &Path, size: Size) -> bool {
        let Some((_, flavor)) = u32::try_from(size.width)
            .ok()
            .zip(u32::try_from(size.height).ok())
            .and_then(|(w, h)| cache::flavor(w, h))
        else {
            return false;
        };
        let Ok(abs) = std::path::absolute(path) else {
            return false;
        };
        let mut p = PathBuf::new();
        for part in abs.components() {
            use std::path::Component;
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    p.pop();
                }
                c => p.push(c.as_os_str()),
            }
        }
        let root = self.native.root();
        if root.as_os_str().is_empty() || p.starts_with(root) {
            return false;
        }
        let Ok(src) = p.metadata() else { return false };
        let is_bundle = src.is_dir() && bundle::bundle_path(&p).as_deref() == Some(p.as_path());
        if !src.is_file() && !is_bundle {
            return false;
        }
        let target = root
            .join(flavor)
            .join(cache::cache_name(&cache::file_uri(&p)));
        use std::os::unix::fs::MetadataExt;
        target
            .metadata()
            .is_ok_and(|m| m.is_file() && m.mtime() >= src.mtime())
    }
    /// The toolkit has no public non-generating, metadata-validating read.
    pub fn cached_thumbnail(
        &self,
        _path: &Path,
        _size: Size,
    ) -> Result<Option<Thumbnail>, CacheOnlyLookupUnavailable> {
        Err(CacheOnlyLookupUnavailable)
    }
    pub fn request_url(&self, url: &crate::Url, size: Size) -> Option<Thumbnail> {
        self.request_thumbnail(&url.to_local_file()?, size)
    }
    pub fn request_thumbnail(&self, path: &Path, size: Size) -> Option<Thumbnail> {
        self.request(path, size, true)
    }
    pub fn generate_thumbnail(&self, path: &Path, size: Size) -> Option<Bitmap<'static>> {
        self.request(path, size, false).map(|t| t.image)
    }
    fn request(&self, path: &Path, mut size: Size, cached: bool) -> Option<Thumbnail> {
        if size.is_empty() {
            return None;
        }
        let p = std::path::absolute(path).ok()?;
        let meta = std::fs::metadata(&p).ok()?;
        let is_bundle = meta.is_dir() && bundle::bundle_path(&p).as_deref() == Some(p.as_path());
        if !is_bundle && !meta.is_file() {
            return None;
        }
        if cached {
            let (e, _) = cache::flavor(size.width as u32, size.height as u32)?;
            size = Size::new(e as i32, e as i32);
        }
        let typ = if is_bundle {
            bundle::TYPE.to_owned()
        } else {
            mime_detection::type_for_file(&p)
        };
        let m = canonical(&typ);
        let handler = self.handlers.command(m);
        let external = || {
            descriptors::run(handler.as_deref()?, &p, size)
                .map(|image| Thumbnail { image, path: None })
        };
        if font(m)
            && let Some(draw) = self.glyphs.clone().or_else(default_glyph_renderer)
        {
            return draw_font(&p, size, &*draw).map(|image| Thumbnail { image, path: None });
        }
        if is_bundle
            || font(m)
            || (!m.starts_with("image/")
                && (m == "application/pdf" || m.starts_with("video/") || handler.is_some()))
        {
            return external();
        }
        let decode = || {
            let bmp = Bitmap::decode_file(&p, size, Scaling::Fit, true);
            (!bmp.is_null()).then_some(bmp)
        };
        if !cached {
            return decode()
                .map(|image| Thumbnail { image, path: None })
                .or_else(external);
        }
        // A failed native request writes a negative cache entry. If an image has
        // an external fallback, probe decode without caching before invoking it.
        if handler.is_some() && decode().is_none() {
            return external();
        }
        if let Some(image) = self
            .native
            .request(&p, size.width as u32, size.height as u32)
        {
            Some(Thumbnail {
                image: Bitmap::from_image(&image),
                path: None,
            })
        } else {
            external()
        }
    }
}

// Scope the optional backend to one preview. Toolkit render_font_glyphs
// registers the source font bytes on each draw; a process-wide backend would
// retain every registration, including repeats for uncached font previews.
#[cfg(feature = "font-previews")]
fn default_glyph_renderer() -> Option<std::sync::Arc<GlyphRenderer>> {
    let text_system = std::sync::OnceLock::new();
    Some(std::sync::Arc::new(move |p, i, text, size, color| {
        let sys = text_system.get_or_init(gpui_platform::current_text_system);
        lawn_toolkit::ui::font_bitmap::render_font_glyphs(p, i, text, size, color, sys.as_ref())
    }))
}
#[cfg(not(feature = "font-previews"))]
fn default_glyph_renderer() -> Option<std::sync::Arc<GlyphRenderer>> {
    None
}

fn draw_font(p: &Path, s: Size, draw: &GlyphRenderer) -> Option<Bitmap<'static>> {
    use lawn_toolkit::base::geometry::PointF;
    use lawn_toolkit::ui::{
        bitmap::Format,
        bitmap_painter::BitmapPainter,
        font_file::{default_font_face, read_font_faces},
        geometry::Color,
    };
    let faces = read_font_faces(p);
    let face = faces.get(default_font_face(&faces))?;
    let text = if face.covers_text("Ag") {
        "Ag".to_owned()
    } else {
        [
            (0x4e00, 0x9fff),
            (0x3042, 0x3093),
            (0xac00, 0xd7a3),
            (0x0621, 0x064a),
            (0x05d0, 0x05ea),
            (0x0905, 0x0939),
            (0x0e01, 0x0e2e),
            (0x0410, 0x044f),
            (0x0391, 0x03c9),
            (0x2190, 0x10ffff),
            (0x21, 0x10ffff),
        ]
        .into_iter()
        .find_map(|(lo, hi)| {
            let word = face.characters(char::from_u32(lo)?, char::from_u32(hi)?, 2);
            (!word.is_empty()).then_some(word)
        })?
    };
    let h = s.height;
    let w = s.width.min((h as f64 * 0.8).round() as i32);
    let cap = h as f64 * 0.36;
    let ink = Color::from_argb(0xff1d1d1f);
    let trial = draw(p, face.index, &text, cap, ink);
    if trial.is_null() {
        return None;
    }
    let scale = (w as f64 * 0.64 / trial.width() as f64).min(cap / trial.height() as f64);
    let letters = draw(p, face.index, &text, (cap * scale).floor(), ink);
    if letters.is_null() {
        return None;
    }
    let mut page = Bitmap::new(w, h, Format::Argb32Premultiplied);
    if page.is_null() {
        return None;
    }
    page.fill(0xfff4f4f6);
    {
        let mut painter = BitmapPainter::new(&mut page);
        painter.draw_bitmap_at(
            PointF::new(
                (w - letters.width()) as f64 / 2.,
                (h - letters.height()) as f64 / 2.,
            )
            .into(),
            &letters,
        );
    }
    Some(page)
}

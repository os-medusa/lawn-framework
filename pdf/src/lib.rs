// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! PDFium-backed Linux PDF documents. Display coordinates start at the top left
//! after rotation and cropping, in points; tile rectangles are scaled pixels.
//! The packaged PDFium build has no V8 or XFA. No PDF actions are executed.
#![cfg(target_os = "linux")]
#[allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    clippy::all
)]
mod ffi;
mod fonts;
use ffi::*;
use lawn_toolkit::base::lru_cache::LruCache;
pub use lawn_toolkit::{
    base::geometry::{PointF, Rect, RectF, SizeF},
    ui::bitmap::{Bitmap, Format},
};
use std::{
    ffi::{CString, OsStr},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr,
    sync::{
        Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    PasswordRequired,
    PasswordWrong,
    Unreadable,
    Runtime(String),
}
impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PasswordRequired => f.write_str("password required"),
            Self::PasswordWrong => f.write_str("wrong password"),
            Self::Unreadable => f.write_str("unreadable PDF"),
            Self::Runtime(e) => write!(f, "PDFium runtime: {e}"),
        }
    }
}
impl std::error::Error for OpenError {}
#[derive(Debug, Clone, Default)]
pub struct Character {
    pub code: u32,
    pub bounds: RectF,
}
#[derive(Debug, Clone, Default)]
pub struct PageText {
    pub characters: Vec<Character>,
}
impl PageText {
    pub fn text(&self, first: usize, count: usize) -> String {
        self.characters
            .iter()
            .skip(first)
            .take(count)
            .map(|c| char::from_u32(c.code).unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    }
}
#[derive(Debug, Clone, Default)]
pub struct Match {
    pub first: usize,
    pub count: usize,
    pub rects: Vec<RectF>,
}
#[derive(Debug, Clone, Copy)]
pub struct Destination {
    pub page: i32,
    pub has_x: bool,
    pub has_y: bool,
    pub x: f64,
    pub y: f64,
}
impl Default for Destination {
    fn default() -> Self {
        Self {
            page: -1,
            has_x: false,
            has_y: false,
            x: 0.,
            y: 0.,
        }
    }
}
#[derive(Debug, Clone, Default)]
pub struct Link {
    pub area: RectF,
    pub destination: Destination,
    pub uri: String,
}
#[derive(Debug, Clone, Default)]
pub struct OutlineItem {
    pub title: String,
    pub destination: Destination,
    pub children: Vec<OutlineItem>,
}
static LOCK: Mutex<()> = Mutex::new(());
fn lock<T>(l: &Mutex<T>) -> MutexGuard<'_, T> {
    l.lock().unwrap_or_else(|e| e.into_inner())
}
static API: OnceLock<Result<Api, String>> = OnceLock::new();
// Called only under LOCK. The library and its Fontconfig hooks outlive every document.
fn api() -> Result<&'static Api, OpenError> {
    API.get_or_init(|| unsafe {
        // Do not silently bind an unrelated libpdfium.so found on the system.
        // A generic distro soname is accepted only on an explicit absolute path.
        let path = match std::env::var_os("LAWN_PDFIUM_LIBRARY") {
            Some(p) if Path::new(&p).is_absolute() => p,
            Some(_) => return Err("LAWN_PDFIUM_LIBRARY requires an absolute trusted path".into()),
            None => OsStr::new("liblawn-pdfium-8158.so").to_owned(),
        };
        let api = Api::new(path).map_err(|e| e.to_string())?;
        let fonts = fonts::initialize()?;
        let c = FPDF_LIBRARY_CONFIG {
            version: 2,
            ..Default::default()
        };
        api.FPDF_InitLibraryWithConfig(&c);
        api.FPDF_SetSystemFontInfo(fonts);
        Ok(api)
    })
    .as_ref()
    .map_err(|e| OpenError::Runtime(e.clone()))
}

struct Page {
    api: &'static Api,
    page: FPDF_PAGE,
    form: FPDF_FORMHANDLE,
    text: FPDF_TEXTPAGE,
    rect: FS_RECTF,
    rotation: i32,
}
impl Page {
    fn shown(&self, x: f64, y: f64) -> PointF {
        let r = &self.rect;
        match self.rotation {
            1 => PointF::new(y - r.bottom as f64, x - r.left as f64),
            2 => PointF::new(r.right as f64 - x, y - r.bottom as f64),
            3 => PointF::new(r.top as f64 - y, r.right as f64 - x),
            _ => PointF::new(x - r.left as f64, r.top as f64 - y),
        }
    }
    fn bounds(&self, l: f64, t: f64, r: f64, b: f64) -> RectF {
        RectF::bounding_rect(self.shown(l, t), self.shown(r, b))
    }
    fn text(&mut self) -> FPDF_TEXTPAGE {
        if self.text.is_null() {
            self.text = unsafe { self.api.FPDFText_LoadPage(self.page) };
        }
        self.text
    }
}
impl Drop for Page {
    fn drop(&mut self) {
        unsafe {
            if !self.text.is_null() {
                self.api.FPDFText_ClosePage(self.text);
            }
            if !self.form.is_null() {
                self.api.FORM_OnBeforeClosePage(self.page, self.form);
            }
            self.api.FPDF_ClosePage(self.page);
        }
    }
}
struct State {
    api: &'static Api,
    doc: FPDF_DOCUMENT,
    form: FPDF_FORMHANDLE,
    _form_info: Box<FPDF_FORMFILLINFO>,
    pages: LruCache<i32, Page>,
}
// SAFETY: all access to these opaque handles, including final destruction, is
// serialized under the same process-wide LOCK. PDFium permits that arrangement.
unsafe impl Send for State {}
impl State {
    fn page(&mut self, i: i32) -> Option<&mut Page> {
        unsafe {
            if i < 0 || i >= self.api.FPDF_GetPageCount(self.doc) {
                return None;
            }
            if !self.pages.contains(&i) {
                let p = self.api.FPDF_LoadPage(self.doc, i);
                if p.is_null() {
                    return None;
                }
                if !self.form.is_null() {
                    self.api.FORM_OnAfterLoadPage(p, self.form);
                }
                let mut rect = FS_RECTF::default();
                self.api.FPDF_GetPageBoundingBox(p, &mut rect);
                self.pages.insert(
                    i,
                    Page {
                        api: self.api,
                        page: p,
                        form: self.form,
                        text: ptr::null_mut(),
                        rect,
                        rotation: self.api.FPDFPage_GetRotation(p).clamp(0, 3),
                    },
                    1,
                );
            }
            self.pages.find(&i)
        }
    }
    fn size(&self, i: i32) -> SizeF {
        let mut s = FS_SIZEF::default();
        unsafe { self.api.FPDF_GetPageSizeByIndexF(self.doc, i, &mut s) };
        SizeF::new(s.width.into(), s.height.into())
    }
}
pub struct Document(Mutex<State>);
impl Drop for Document {
    fn drop(&mut self) {
        let _g = lock(&LOCK);
        let s = self.0.get_mut().unwrap_or_else(|e| e.into_inner());
        s.pages.clear();
        unsafe {
            if !s.form.is_null() {
                s.api.FPDFDOC_ExitFormFillEnvironment(s.form);
            }
            s.api.FPDF_CloseDocument(s.doc);
        }
    }
}
unsafe extern "C" fn pause(p: *mut IFSDK_PAUSE) -> i32 {
    unsafe {
        let u = (*p).user.cast::<AtomicBool>();
        (!u.is_null() && (*u).load(Ordering::Relaxed)) as i32
    }
}
impl Document {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, OpenError> {
        Self::open_with_password(path, "")
    }
    pub fn open_with_password(path: impl AsRef<Path>, pw: &str) -> Result<Self, OpenError> {
        let _g = lock(&LOCK);
        let a = api()?;
        let path = CString::new(path.as_ref().as_os_str().as_bytes())
            .map_err(|_| OpenError::Unreadable)?;
        let pass = CString::new(pw).map_err(|_| OpenError::PasswordWrong)?;
        unsafe {
            let doc = a.FPDF_LoadDocument(
                path.as_ptr(),
                if pw.is_empty() {
                    ptr::null()
                } else {
                    pass.as_ptr()
                },
            );
            if doc.is_null() {
                return Err(
                    if a.FPDF_GetLastError() == std::ffi::c_ulong::from(FPDF_ERR_PASSWORD) {
                        if pw.is_empty() {
                            OpenError::PasswordRequired
                        } else {
                            OpenError::PasswordWrong
                        }
                    } else {
                        OpenError::Unreadable
                    },
                );
            }
            let mut info = Box::new(FPDF_FORMFILLINFO {
                version: 1,
                ..Default::default()
            });
            let form = a.FPDFDOC_InitFormFillEnvironment(doc, &mut *info);
            Ok(Self(Mutex::new(State {
                doc,
                form,
                api: a,
                _form_info: info,
                pages: LruCache::new(6),
            })))
        }
    }
    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let _g = lock(&LOCK);
        f(&mut lock(&self.0))
    }
    pub fn page_count(&self) -> i32 {
        self.with(|s| unsafe { s.api.FPDF_GetPageCount(s.doc) })
    }
    pub fn page_size(&self, i: i32) -> SizeF {
        self.with(|s| s.size(i))
    }
    pub fn page_sizes(&self) -> Vec<SizeF> {
        self.with(|s| {
            (0..unsafe { s.api.FPDF_GetPageCount(s.doc) })
                .map(|i| s.size(i))
                .collect()
        })
    }
    pub fn render(
        &self,
        i: i32,
        scale: f64,
        r: Rect,
        cancelled: Option<&AtomicBool>,
    ) -> Bitmap<'static> {
        let stop = || cancelled.is_some_and(|c| c.load(Ordering::Relaxed));
        if r.is_empty() || !scale.is_finite() || scale <= 0. || stop() {
            return Bitmap::default();
        }
        self.with(|s| unsafe {
            let Some(p) = s.page(i) else {
                return Bitmap::default();
            };
            if stop() {
                return Bitmap::default();
            }
            let a = p.api;
            let w = (a.FPDF_GetPageWidthF(p.page) as f64 * scale).round();
            let h = (a.FPDF_GetPageHeightF(p.page) as f64 * scale).round();
            if w <= 0. || h <= 0. || w > i32::MAX as f64 || h > i32::MAX as f64 {
                return Bitmap::default();
            }
            let (Some(x), Some(y)) = (r.x().checked_neg(), r.y().checked_neg()) else {
                return Bitmap::default();
            };
            let mut bitmap = Bitmap::new(r.width(), r.height(), Format::Argb32Premultiplied);
            if bitmap.is_null() {
                return bitmap;
            }
            let stride = bitmap.stride() as i32;
            let bmp = a.FPDFBitmap_CreateEx(
                r.width(),
                r.height(),
                FPDFBitmap_BGRA as i32,
                bitmap.bits_mut().as_mut_ptr().cast(),
                stride,
            );
            if bmp.is_null() {
                return Bitmap::default();
            }
            a.FPDFBitmap_FillRect(bmp, 0, 0, r.width(), r.height(), 0xffffffff);
            let mut pause = IFSDK_PAUSE {
                version: 1,
                NeedToPauseNow: Some(pause),
                user: cancelled.map_or(ptr::null_mut(), |c| ptr::from_ref(c).cast_mut().cast()),
            };
            let mut st = a.FPDF_RenderPageBitmap_Start(
                bmp,
                p.page,
                x,
                y,
                w as i32,
                h as i32,
                0,
                FPDF_ANNOT as i32,
                &mut pause,
            );
            while st == FPDF_RENDER_TOBECONTINUED as i32 && !stop() {
                st = a.FPDF_RenderPage_Continue(p.page, &mut pause);
            }
            a.FPDF_RenderPage_Close(p.page);
            let done = st == FPDF_RENDER_DONE as i32 && !stop();
            if done && !p.form.is_null() {
                a.FPDF_FFLDraw(
                    p.form,
                    bmp,
                    p.page,
                    x,
                    y,
                    w as i32,
                    h as i32,
                    0,
                    FPDF_ANNOT as i32,
                );
            }
            a.FPDFBitmap_Destroy(bmp);
            if done { bitmap } else { Bitmap::default() }
        })
    }
    pub fn text(&self, i: i32) -> PageText {
        self.with(|s| unsafe {
            let mut out = PageText::default();
            let Some(p) = s.page(i) else { return out };
            let t = p.text();
            if t.is_null() {
                return out;
            }
            for j in 0..p.api.FPDFText_CountChars(t) {
                let (mut l, mut r, mut b, mut hi) = (0., 0., 0., 0.);
                let bounds = if p.api.FPDFText_IsGenerated(t, j) == 0
                    && p.api
                        .FPDFText_GetCharBox(t, j, &mut l, &mut r, &mut b, &mut hi)
                        != 0
                {
                    p.bounds(l, hi, r, b)
                } else {
                    RectF::default()
                };
                out.characters.push(Character {
                    code: p.api.FPDFText_GetUnicode(t, j),
                    bounds,
                });
            }
            out
        })
    }
    pub fn find(&self, i: i32, query: &str, match_case: bool) -> Vec<Match> {
        if query.is_empty() {
            return vec![];
        }
        self.with(|s| unsafe {
            let mut out = vec![];
            let Some(p) = s.page(i) else { return out };
            let t = p.text();
            if t.is_null() {
                return out;
            }
            let q: Vec<u16> = query.encode_utf16().chain([0]).collect();
            let a = p.api;
            let h = a.FPDFText_FindStart(
                t,
                q.as_ptr(),
                if match_case { FPDF_MATCHCASE.into() } else { 0 },
                0,
            );
            if h.is_null() {
                return out;
            }
            while a.FPDFText_FindNext(h) != 0 {
                let j = a.FPDFText_GetSchResultIndex(h);
                let n = a.FPDFText_GetSchCount(h);
                if j < 0 || n <= 0 {
                    break;
                }
                let mut rects = vec![];
                for k in 0..a.FPDFText_CountRects(t, j, n) {
                    let (mut l, mut hi, mut r, mut b) = (0., 0., 0., 0.);
                    if a.FPDFText_GetRect(t, k, &mut l, &mut hi, &mut r, &mut b) != 0 {
                        rects.push(p.bounds(l, hi, r, b));
                    }
                }
                out.push(Match {
                    first: j as usize,
                    count: n as usize,
                    rects,
                });
            }
            a.FPDFText_FindClose(h);
            out
        })
    }
    pub fn links(&self, i: i32) -> Vec<Link> {
        self.with(|s| unsafe {
            let mut out = vec![];
            let doc = s.doc;
            let Some(p) = s.page(i) else { return out };
            let a = p.api;
            let mut pos = 0;
            let mut link = ptr::null_mut();
            while a.FPDFLink_Enumerate(p.page, &mut pos, &mut link) != 0 {
                let mut r = FS_RECTF::default();
                if a.FPDFLink_GetAnnotRect(link, &mut r) == 0 {
                    continue;
                }
                let dest = a.FPDFLink_GetDest(doc, link);
                let action = if dest.is_null() {
                    a.FPDFLink_GetAction(link)
                } else {
                    ptr::null_mut()
                };
                let (destination, uri) = follow(a, doc, dest, action);
                if destination.page >= 0 || !uri.is_empty() {
                    out.push(Link {
                        area: p.bounds(
                            r.left.into(),
                            r.top.into(),
                            r.right.into(),
                            r.bottom.into(),
                        ),
                        destination,
                        uri,
                    });
                }
            }
            out
        })
    }
    pub fn outline(&self) -> Vec<OutlineItem> {
        self.with(|s| outline(s, ptr::null_mut(), 0, &mut 0))
    }
    pub fn position(&self, d: Destination) -> PointF {
        self.with(|s| {
            let Some(p) = s.page(d.page) else {
                return PointF::default();
            };
            let pt = p.shown(
                if d.has_x { d.x } else { p.rect.left.into() },
                if d.has_y { d.y } else { p.rect.top.into() },
            );
            PointF::new(pt.x.max(0.), pt.y.max(0.))
        })
    }
}
fn follow(
    a: &Api,
    doc: FPDF_DOCUMENT,
    mut dest: FPDF_DEST,
    act: FPDF_ACTION,
) -> (Destination, String) {
    unsafe {
        let mut d = Destination::default();
        let mut uri = String::new();
        if dest.is_null() && !act.is_null() {
            match a.FPDFAction_GetType(act) as u32 {
                PDFACTION_GOTO => dest = a.FPDFAction_GetDest(doc, act),
                PDFACTION_URI => {
                    let n = a.FPDFAction_GetURIPath(doc, act, ptr::null_mut(), 0);
                    if n > 0 {
                        let mut bytes = vec![0u8; n as usize];
                        if a.FPDFAction_GetURIPath(doc, act, bytes.as_mut_ptr().cast(), n) == n {
                            uri = String::from_utf8_lossy(
                                bytes.split(|b| *b == 0).next().unwrap_or_default(),
                            )
                            .into_owned();
                        }
                    }
                }
                _ => {}
            }
        }
        if !dest.is_null() {
            d.page = a.FPDFDest_GetDestPageIndex(doc, dest);
            let (mut hx, mut hy, mut hz, mut x, mut y, mut z) = (0, 0, 0, 0., 0., 0.);
            if d.page >= 0
                && a.FPDFDest_GetLocationInPage(
                    dest, &mut hx, &mut hy, &mut hz, &mut x, &mut y, &mut z,
                ) != 0
            {
                d.has_x = hx != 0;
                d.has_y = hy != 0;
                d.x = x.into();
                d.y = y.into();
            }
        }
        (d, uri)
    }
}
fn outline(s: &State, parent: FPDF_BOOKMARK, depth: u32, count: &mut usize) -> Vec<OutlineItem> {
    let mut items = vec![];
    if depth > 32 {
        return items;
    }
    unsafe {
        let a = s.api;
        let mut b = a.FPDFBookmark_GetFirstChild(s.doc, parent);
        while !b.is_null() && *count < 10000 {
            *count += 1;
            let n = a.FPDFBookmark_GetTitle(b, ptr::null_mut(), 0);
            let mut units = vec![0u16; (n as usize).div_ceil(2)];
            if n > 0 {
                a.FPDFBookmark_GetTitle(b, units.as_mut_ptr().cast(), n);
            }
            let title =
                String::from_utf16_lossy(units.split(|u| *u == 0).next().unwrap_or_default());
            let d = a.FPDFBookmark_GetDest(s.doc, b);
            let act = if d.is_null() {
                a.FPDFBookmark_GetAction(b)
            } else {
                ptr::null_mut()
            };
            let (destination, _) = follow(a, s.doc, d, act);
            items.push(OutlineItem {
                title,
                destination,
                children: outline(s, b, depth + 1, count),
            });
            b = a.FPDFBookmark_GetNextSibling(s.doc, b);
        }
    }
    items
}

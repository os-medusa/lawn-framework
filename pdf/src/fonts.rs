// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! PDFium font callbacks: Fontconfig chooses the matching face, including
//! language coverage for CJK. For collections, SFNT table offsets are taken
//! from the selected face's directory. No enumeration or process is needed.
use super::ffi::*;
#[allow(
    non_camel_case_types,
    non_upper_case_globals,
    non_snake_case,
    dead_code,
    clippy::all
)]
#[path = "fontconfig.rs"]
mod fc;
use fc::*;
use std::{
    ffi::{CStr, CString, OsStr, c_char, c_ulong, c_void},
    fs::File,
    io::{Read, Seek, SeekFrom},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    ptr,
    sync::OnceLock,
};
static FC: OnceLock<Result<Fc, String>> = OnceLock::new();
fn fc() -> Option<&'static Fc> {
    FC.get()?.as_ref().ok()
}
pub(super) fn initialize() -> Result<*mut FPDF_SYSFONTINFO, String> {
    FC.get_or_init(|| unsafe { Fc::new("libfontconfig.so.1").map_err(|e| e.to_string()) })
        .as_ref()
        .map_err(Clone::clone)?;
    Ok(Box::into_raw(Box::new(FPDF_SYSFONTINFO {
        version: 1,
        Release: Some(release),
        EnumFonts: Some(enumerate),
        MapFont: Some(map),
        GetFont: Some(get),
        GetFontData: Some(data),
        GetFaceName: Some(name),
        GetFontCharset: Some(charset),
        DeleteFont: Some(delete),
    })))
}
struct Font {
    path: PathBuf,
    family: CString,
    charset: i32,
    file_size: u32,
    face_offset: u32,
    tables: Vec<u8>,
}
const TTC: u32 = 0x74746366;
fn u32be(p: &[u8]) -> u32 {
    u32::from_be_bytes([p[0], p[1], p[2], p[3]])
}
impl Font {
    fn open(path: PathBuf, family: CString, charset: i32, index: i32) -> Option<Self> {
        let mut f = File::open(&path).ok()?;
        let size = f.metadata().ok()?.len().try_into().ok()?;
        let mut hdr = [0u8; 12];
        f.read_exact(&mut hdr).ok()?;
        let mut off = 0;
        if u32be(&hdr) == TTC {
            let index = u32::try_from(index).ok()?;
            if index >= u32be(&hdr[8..]) {
                return None;
            }
            f.seek(SeekFrom::Start(12 + 4 * u64::from(index))).ok()?;
            let mut word = [0; 4];
            f.read_exact(&mut word).ok()?;
            off = u32be(&word);
            f.seek(SeekFrom::Start(off.into())).ok()?;
            f.read_exact(&mut hdr).ok()?;
        }
        if !matches!(&hdr[..4], b"OTTO" | b"true" | b"typ1" | b"\x00\x01\x00\x00") {
            return None;
        }
        let mut tables = vec![0; 16 * usize::from(u16::from_be_bytes([hdr[4], hdr[5]]))];
        f.read_exact(&mut tables).ok()?;
        Some(Self {
            path,
            family,
            charset,
            file_size: size,
            face_offset: off,
            tables,
        })
    }
    fn range(&self, tag: u32) -> Option<(u32, u32)> {
        if tag == 0 || tag == TTC {
            return ((tag == 0) == (self.face_offset == 0)).then_some((0, self.file_size));
        }
        self.tables
            .as_chunks::<16>()
            .0
            .iter()
            .find(|e| u32be(&e[..]) == tag)
            .and_then(|e| {
                let o = u32be(&e[8..]);
                let n = u32be(&e[12..]);
                (o.checked_add(n)? <= self.file_size).then_some((o, n))
            })
    }
}
struct Pattern<'a>(&'a Fc, *mut FcPattern);
impl Drop for Pattern<'_> {
    fn drop(&mut self) {
        unsafe { self.0.FcPatternDestroy(self.1) }
    }
}
fn language(cs: i32) -> Option<&'static CStr> {
    Some(match cs as u32 {
        FXFONT_SHIFTJIS_CHARSET => c"ja",
        FXFONT_HANGEUL_CHARSET => c"ko",
        FXFONT_GB2312_CHARSET => c"zh-cn",
        FXFONT_CHINESEBIG5_CHARSET => c"zh-tw",
        FXFONT_GREEK_CHARSET => c"el",
        FXFONT_HEBREW_CHARSET => c"he",
        FXFONT_ARABIC_CHARSET => c"ar",
        FXFONT_CYRILLIC_CHARSET => c"ru",
        FXFONT_THAI_CHARSET => c"th",
        FXFONT_VIETNAMESE_CHARSET => c"vi",
        _ => return None,
    })
}
unsafe fn match_font(
    weight: i32,
    italic: i32,
    cs: i32,
    pitch: i32,
    face: *const c_char,
    exact: *mut i32,
) -> Option<Font> {
    unsafe {
        let f = fc()?;
        let p = f.FcPatternCreate();
        if p.is_null() {
            return None;
        }
        let _input = Pattern(f, p);
        let family = if face.is_null() {
            CString::default()
        } else {
            CString::new(
                CStr::from_ptr(face)
                    .to_bytes()
                    .split(|x| *x == b',')
                    .next()?,
            )
            .ok()?
        };
        if !family.as_bytes().is_empty() {
            f.FcPatternAddString(p, c"family".as_ptr(), family.as_ptr().cast());
        }
        f.FcPatternAddInteger(
            p,
            c"weight".as_ptr(),
            f.FcWeightFromOpenType(if weight > 0 { weight } else { 400 }),
        );
        f.FcPatternAddInteger(
            p,
            c"slant".as_ptr(),
            if italic != 0 {
                FC_SLANT_ITALIC
            } else {
                FC_SLANT_ROMAN
            } as i32,
        );
        if pitch & 1 != 0 {
            f.FcPatternAddInteger(p, c"spacing".as_ptr(), FC_MONO as i32);
        }
        let serif = [
            "Song", "Ming", "Mincho", "Serif", "Times", "Roman", "Georgia", "Garamond",
        ]
        .iter()
        .any(|s| family.to_string_lossy().contains(s));
        f.FcPatternAddString(
            p,
            c"family".as_ptr(),
            if serif { c"serif" } else { c"sans-serif" }.as_ptr().cast(),
        );
        let lang = language(cs);
        if let Some(l) = lang {
            f.FcPatternAddString(p, c"lang".as_ptr(), l.as_ptr().cast());
        }
        f.FcConfigSubstitute(ptr::null_mut(), p, _FcMatchKind_FcMatchPattern);
        f.FcDefaultSubstitute(p);
        let mut result = _FcResult_FcResultNoMatch;
        let mut m = ptr::null_mut();
        if let Some(l) = lang {
            let set = f.FcFontSort(ptr::null_mut(), p, 1, ptr::null_mut(), &mut result);
            if !set.is_null() {
                for i in 0..(*set).nfont {
                    let font = *(*set).fonts.add(i as usize);
                    let mut ls = ptr::null_mut();
                    if f.FcPatternGetLangSet(font, c"lang".as_ptr(), 0, &mut ls)
                        == _FcResult_FcResultMatch
                        && !ls.is_null()
                        && f.FcLangSetHasLang(ls, l.as_ptr().cast())
                            != _FcLangResult_FcLangDifferentLang
                    {
                        m = f.FcFontRenderPrepare(ptr::null_mut(), p, font);
                        if !m.is_null() {
                            break;
                        }
                    }
                }
                f.FcFontSetDestroy(set);
            }
        }
        if m.is_null() {
            m = f.FcFontMatch(ptr::null_mut(), p, &mut result);
        }
        if m.is_null() {
            return None;
        }
        // Fontconfig can prefer a WOFF2/system web font. PDFium requests
        // SFNT tables; don't report a fake face for a compressed webfont.
        let read = |m| -> Option<Font> {
            let _matched = Pattern(f, m);
            let mut path = ptr::null_mut();
            if f.FcPatternGetString(m, c"file".as_ptr(), 0, &mut path) != _FcResult_FcResultMatch
                || path.is_null()
            {
                return None;
            }
            let mut index = 0;
            f.FcPatternGetInteger(m, c"index".as_ptr(), 0, &mut index);
            let mut matched = ptr::null_mut();
            let actual = if f.FcPatternGetString(m, c"family".as_ptr(), 0, &mut matched)
                == _FcResult_FcResultMatch
                && !matched.is_null()
            {
                CStr::from_ptr(matched.cast()).to_owned()
            } else {
                CString::default()
            };
            Font::open(
                PathBuf::from(OsStr::from_bytes(CStr::from_ptr(path.cast()).to_bytes())),
                actual,
                cs,
                index,
            )
        };
        let mut font = read(m);
        if font.is_none() {
            let set = f.FcFontSort(ptr::null_mut(), p, 0, ptr::null_mut(), &mut result);
            if !set.is_null() {
                for i in 0..(*set).nfont {
                    let candidate = *(*set).fonts.add(i as usize);
                    if let Some(l) = lang {
                        let mut ls = ptr::null_mut();
                        if f.FcPatternGetLangSet(candidate, c"lang".as_ptr(), 0, &mut ls)
                            != _FcResult_FcResultMatch
                            || ls.is_null()
                            || f.FcLangSetHasLang(ls, l.as_ptr().cast())
                                == _FcLangResult_FcLangDifferentLang
                        {
                            continue;
                        }
                    }
                    let pat = f.FcFontRenderPrepare(ptr::null_mut(), p, candidate);
                    if !pat.is_null() {
                        font = read(pat);
                        if font.is_some() {
                            break;
                        }
                    }
                }
                f.FcFontSetDestroy(set);
            }
        }
        let font = font?;
        if !exact.is_null() {
            *exact = (!family.as_bytes().is_empty()
                && f.FcStrCmpIgnoreCase(family.as_ptr().cast(), font.family.as_ptr().cast()) == 0)
                as i32;
        }
        Some(font)
    }
}
unsafe extern "C" fn map(
    _: *mut FPDF_SYSFONTINFO,
    w: i32,
    it: i32,
    cs: i32,
    p: i32,
    n: *const c_char,
    e: *mut i32,
) -> *mut c_void {
    unsafe {
        match_font(w, it, cs, p, n, e)
            .map_or(ptr::null_mut(), |f| Box::into_raw(Box::new(f)).cast())
    }
}
unsafe extern "C" fn get(s: *mut FPDF_SYSFONTINFO, n: *const c_char) -> *mut c_void {
    unsafe {
        map(
            s,
            400,
            0,
            FXFONT_DEFAULT_CHARSET as i32,
            0,
            n,
            ptr::null_mut(),
        )
    }
}
unsafe extern "C" fn data(
    _: *mut FPDF_SYSFONTINFO,
    h: *mut c_void,
    t: u32,
    buf: *mut u8,
    size: c_ulong,
) -> c_ulong {
    unsafe {
        let Some(f) = h.cast::<Font>().as_ref() else {
            return 0;
        };
        let Some((o, n)) = f.range(t) else { return 0 };
        if n == 0 || buf.is_null() || size < c_ulong::from(n) {
            return n.into();
        }
        let Ok(mut file) = File::open(&f.path) else {
            return 0;
        };
        if file.seek(SeekFrom::Start(o.into())).is_err()
            || file
                .read_exact(std::slice::from_raw_parts_mut(buf, n as usize))
                .is_err()
        {
            return 0;
        }
        n.into()
    }
}
unsafe extern "C" fn name(
    _: *mut FPDF_SYSFONTINFO,
    h: *mut c_void,
    out: *mut c_char,
    n: c_ulong,
) -> c_ulong {
    unsafe {
        let Some(f) = h.cast::<Font>().as_ref() else {
            return 0;
        };
        let b = f.family.as_bytes_with_nul();
        if !out.is_null() && n as usize >= b.len() {
            ptr::copy_nonoverlapping(b.as_ptr(), out.cast(), b.len());
        }
        b.len() as c_ulong
    }
}
unsafe extern "C" fn charset(_: *mut FPDF_SYSFONTINFO, h: *mut c_void) -> i32 {
    unsafe { h.cast::<Font>().as_ref().map_or(0, |f| f.charset) }
}
unsafe extern "C" fn delete(_: *mut FPDF_SYSFONTINFO, h: *mut c_void) {
    if !h.is_null() {
        unsafe { drop(Box::from_raw(h.cast::<Font>())) }
    }
}
unsafe extern "C" fn release(_: *mut FPDF_SYSFONTINFO) {}
unsafe extern "C" fn enumerate(_: *mut FPDF_SYSFONTINFO, _: *mut c_void) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fontconfig_maps_reads_and_releases_real_system_face() {
        // The real system Fontconfig registry is read-only. No test font is installed.
        let _guard = super::super::lock(&super::super::LOCK);
        let cfg = initialize().unwrap();
        unsafe {
            let h = map(
                cfg,
                400,
                0,
                FXFONT_CYRILLIC_CHARSET as i32,
                0,
                c"sans-serif".as_ptr(),
                ptr::null_mut(),
            );
            assert!(!h.is_null());
            assert_eq!(charset(cfg, h), FXFONT_CYRILLIC_CHARSET as i32);
            let n = name(cfg, h, ptr::null_mut(), 0);
            assert!(n > 1);
            let mut family = vec![0u8; n as usize];
            assert_eq!(name(cfg, h, family.as_mut_ptr().cast(), n), n);
            assert_eq!(family.last(), Some(&0));
            let tag = u32::from_be_bytes(*b"head");
            let size = data(cfg, h, tag, ptr::null_mut(), 0);
            assert!(size >= 54);
            let mut bytes = vec![0; size as usize];
            assert_eq!(data(cfg, h, tag, bytes.as_mut_ptr(), size), size);
            assert_eq!(&bytes[12..16], &[0x5f, 0x0f, 0x3c, 0xf5]);
            delete(cfg, h);
            drop(Box::from_raw(cfg));
        }
    }
    #[test]
    fn collection_uses_selected_face_table_offset() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("sample.ttc");
        let mut bytes = vec![0u8; 64];
        bytes[0..4].copy_from_slice(b"ttcf");
        bytes[8..12].copy_from_slice(&1u32.to_be_bytes());
        bytes[12..16].copy_from_slice(&20u32.to_be_bytes());
        bytes[20..24].copy_from_slice(b"\x00\x01\x00\x00");
        bytes[24..26].copy_from_slice(&1u16.to_be_bytes());
        bytes[32..36].copy_from_slice(b"name");
        bytes[40..44].copy_from_slice(&55u32.to_be_bytes());
        bytes[44..48].copy_from_slice(&3u32.to_be_bytes());
        bytes[55..58].copy_from_slice(b"abc");
        std::fs::write(&p, &bytes).unwrap();
        let f = Font::open(p.clone(), CString::default(), 0, 0).unwrap();
        assert_eq!(f.range(0), None);
        assert_eq!(f.range(TTC), Some((0, 64)));
        assert_eq!(f.range(u32::from_be_bytes(*b"name")), Some((55, 3)));
        assert!(Font::open(p, CString::default(), 0, 1).is_none());
    }
}

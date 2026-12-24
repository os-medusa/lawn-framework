// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Integration tests require the real pinned 8158 library. Never skip on load failure.
use lawn_framework_pdf::{Bitmap, Destination, Document, OpenError, PointF, Rect, RectF, SizeF};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};
fn fixture(n: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(n)
}
fn sample() -> Document {
    Document::open(fixture("sample.pdf"))
        .expect("set LAWN_PDFIUM_LIBRARY to the pinned PDFium library")
}
fn near(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() <= t, "{a} vs {b}, tolerance {t}");
}
#[test]
fn pages_have_their_count_and_shown_size() {
    let d = sample();
    assert_eq!(d.page_count(), 2);
    assert_eq!(d.page_size(0), SizeF::new(200., 100.));
    assert_eq!(d.page_size(1), SizeF::new(400., 300.));
    assert_eq!(d.page_size(-1), SizeF::default());
}
#[test]
fn thumbnail_first_page_honors_rotation() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("preview.png");
    let desc = include_str!("../lawn-pdf.thumbnailer");
    assert!(
        desc.lines()
            .any(|s| s == "Exec=lawn-pdf-thumbnailer %i %o %s")
    );
    assert!(desc.contains("MimeType=application/pdf;"));
    let run = |i: &Path, size: &str| {
        Command::new(env!("CARGO_BIN_EXE_lawn-pdf-thumbnailer"))
            .arg(i)
            .arg(&out)
            .arg(size)
            .status()
            .unwrap()
            .code()
            .unwrap()
    };
    let input = dir.path().join("two pages.pdf");
    std::fs::copy(fixture("sample.pdf"), &input).unwrap();
    assert_eq!(run(&input, "128"), 0);
    let bmp = Bitmap::decode(&std::fs::read(&out).unwrap());
    assert_eq!((bmp.width(), bmp.height()), (128, 64));
    assert_eq!(bmp.pixel(4, 4), 0xffff0000);
    assert_eq!(bmp.pixel(120, 55), 0xffffffff);
    assert_eq!(run(&fixture("rotated.pdf"), "128"), 0);
    let rot = Bitmap::decode(&std::fs::read(&out).unwrap());
    assert_eq!((rot.width(), rot.height()), (64, 128));
    assert_eq!(rot.pixel(60, 4), 0xffff0000);
    std::fs::remove_file(&out).unwrap();
    let damaged = dir.path().join("damaged.pdf");
    std::fs::write(&damaged, b"broken").unwrap();
    assert_eq!(run(&damaged, "128"), 1);
    assert_eq!(run(&fixture("protected.pdf"), "128"), 1);
    assert_eq!(run(&input, "1025"), 1);
    assert!(!out.exists());
}
#[test]
fn pages_render_at_scale_and_in_parts() {
    let d = sample();
    let p = d.render(0, 1., Rect::new(0, 0, 200, 100), None);
    assert_eq!(p.width(), 200);
    assert_eq!(p.pixel(5, 5), 0xffff0000);
    assert_eq!(p.pixel(190, 90), 0xffffffff);
    let big = d.render(0, 2., Rect::new(0, 0, 400, 200), None);
    assert_eq!(big.pixel(35, 35), 0xffff0000);
    assert_eq!(big.pixel(45, 45), 0xffffffff);
    let tile = d.render(0, 2., Rect::new(20, 20, 40, 40), None);
    assert_eq!(tile.width(), 40);
    assert_eq!(tile.pixel(15, 15), 0xffff0000);
    assert_eq!(tile.pixel(25, 25), 0xffffffff);
    let cancel = AtomicBool::new(true);
    assert!(
        d.render(0, 1., Rect::new(0, 0, 200, 100), Some(&cancel))
            .is_null()
    );
    assert!(d.render(5, 1., Rect::new(0, 0, 10, 10), None).is_null());
}
#[test]
fn text_has_characters_and_boxes() {
    let d = sample();
    let t = d.text(0);
    assert_eq!(t.text(0, usize::MAX), "Hello Cutefish");
    let h = t.characters[0].bounds;
    near(h.left(), 30., 1.5);
    near(h.bottom(), 50., 1.5);
    assert!(h.height() > 5.);
    let m = d.find(0, "cutefish", false);
    assert_eq!(m.len(), 1);
    assert_eq!((m[0].first, m[0].count, m[0].rects.len()), (6, 8, 1));
    assert!(m[0].rects[0].left() > h.right());
    assert!(d.find(0, "cutefish", true).is_empty());
}
#[test]
fn links_to_page_or_address() {
    let d = sample();
    let l = d.links(0);
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].uri, "https://cutefish.org");
    assert_eq!(l[0].area, RectF::new(100., 70., 100., 30.));
    assert_eq!(l[1].destination.page, 1);
    assert_eq!(l[1].area, RectF::new(100., 0., 100., 30.));
}
#[test]
fn outline_is_a_tree() {
    let d = sample();
    let o = d.outline();
    assert_eq!(o.len(), 2);
    assert_eq!((&*o[0].title, o[0].destination.page), ("First", 0));
    assert_eq!((&*o[1].title, o[1].destination.page), ("Second", 1));
    assert_eq!(o[1].children.len(), 1);
    assert_eq!(o[1].children[0].title, "Child");
    assert_eq!(
        d.page_sizes(),
        [SizeF::new(200., 100.), SizeF::new(400., 300.)]
    );
}
#[test]
fn standard_fonts_draw() {
    let b = sample().render(0, 2., Rect::new(0, 0, 400, 200), None);
    let mut ink = 0;
    for y in 70..105 {
        for x in 60..250 {
            ink += i32::from((b.pixel(x, y) & 0xff) < 128);
        }
    }
    assert!(ink > 200);
}
#[test]
fn turned_and_cropped_positions() {
    for (r, size, base, rect, dest) in [
        (
            0,
            (200., 100.),
            (30., 50.),
            (50., 60., 100., 20.),
            (20., 20.),
        ),
        (
            90,
            (100., 200.),
            (50., 30.),
            (20., 50., 20., 100.),
            (80., 20.),
        ),
        (
            180,
            (200., 100.),
            (170., 50.),
            (50., 20., 100., 20.),
            (180., 80.),
        ),
        (
            270,
            (100., 200.),
            (50., 170.),
            (60., 50., 20., 100.),
            (20., 180.),
        ),
    ] {
        let doc = Document::open(fixture(&format!("crop-{r}.pdf"))).unwrap();
        assert_eq!(doc.page_size(0), SizeF::new(size.0, size.1));
        let txt = doc.text(0);
        assert_eq!(txt.text(0, 4), "Turn");
        let t = txt.characters[0].bounds;
        let pt = match r {
            0 => (t.left(), t.bottom()),
            90 => (t.left(), t.top()),
            180 => (t.right(), t.top()),
            _ => (t.right(), t.bottom()),
        };
        near(pt.0, base.0, 1.5);
        near(pt.1, base.1, 1.5);
        let m = doc.find(0, "turn", false);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].rects.len(), 1);
        let m = m[0].rects[0];
        for c in txt.characters.iter().take(4) {
            let b = c.bounds;
            assert!(
                b.left() >= m.left() - 0.5
                    && b.right() <= m.right() + 0.5
                    && b.top() >= m.top() - 0.5
                    && b.bottom() <= m.bottom() + 0.5
            );
        }
        let l = doc.links(0);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].area, RectF::new(rect.0, rect.1, rect.2, rect.3));
        let pt = doc.position(l[0].destination);
        near(pt.x, dest.0, 0.01);
        near(pt.y, dest.1, 0.01);
    }
}
#[test]
fn password_requested_and_checked() {
    let p = fixture("protected.pdf");
    assert!(matches!(
        Document::open(&p),
        Err(OpenError::PasswordRequired)
    ));
    assert!(matches!(
        Document::open_with_password(&p, "wrong"),
        Err(OpenError::PasswordWrong)
    ));
    assert!(
        Document::open_with_password(&p, "secret")
            .unwrap()
            .text(0)
            .text(0, usize::MAX)
            .contains("Secret page")
    );
}
#[test]
fn damaged_and_missing_files_are_unreadable() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("test.pdf");
    assert!(matches!(Document::open(&p), Err(OpenError::Unreadable)));
    std::fs::write(&p, b"not a PDF").unwrap();
    assert!(matches!(Document::open(&p), Err(OpenError::Unreadable)));
    let bytes = std::fs::read(fixture("sample.pdf")).unwrap();
    std::fs::write(&p, &bytes[..40]).unwrap();
    assert!(matches!(Document::open(&p), Err(OpenError::Unreadable)));
    let k = bytes.windows(7).position(|b| b == b"8 0 obj").unwrap();
    std::fs::write(&p, &bytes[..k]).unwrap();
    if let Ok(d) = Document::open(&p) {
        for i in 0..d.page_count() {
            let _ = d.render(i, 1., Rect::new(0, 0, 50, 50), None);
        }
    }
}
#[test]
fn calls_from_several_threads_take_turns() {
    let d = sample();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                for j in 0..10 {
                    assert!(
                        !d.render(j % 2, 1.5, Rect::new(0, 0, 100, 100), None)
                            .is_null()
                    );
                    assert_eq!(d.text(0).text(0, 5), "Hello");
                }
            });
        }
    });
}
#[test]
fn out_of_range_and_bad_scale() {
    let d = sample();
    assert!(d.text(-1).characters.is_empty());
    assert!(d.find(9, "query", true).is_empty());
    assert!(d.links(-2).is_empty());
    assert_eq!(d.position(Destination::default()), PointF::default());
    assert!(
        d.render(0, f64::INFINITY, Rect::new(0, 0, 5, 5), None)
            .is_null()
    );
}

#[test]
fn evicted_text_pages_can_be_reopened_and_documents_dropped() {
    // Eight distinct pages, sharing standard font + stream. Exceed the six-page
    // LRU, revisit closed page and text handles, and repeat after document drop.
    use std::fmt::Write;
    let kids = (5..=12)
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    let stream = "BT /F1 12 Tf 5 20 Td (Cache) Tj ET";
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!("<< /Type /Pages /Kids [{kids}] /Count 8 >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ),
    ];
    for n in 0..8 {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} 40] /Contents 4 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 60+n));
    }
    let mut pdf = String::from("%PDF-1.7\n");
    let mut offsets = vec![];
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        writeln!(pdf, "{} 0 obj\n{obj}\nendobj", i + 1).unwrap();
    }
    let xref = pdf.len();
    writeln!(pdf, "xref\n0 {}\n0000000000 65535 f ", objects.len() + 1).unwrap();
    for off in offsets {
        writeln!(pdf, "{off:010} 00000 n ").unwrap();
    }
    writeln!(
        pdf,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
        objects.len() + 1
    )
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("eight.pdf");
    std::fs::write(&path, pdf).unwrap();
    for _ in 0..3 {
        let d = Document::open(&path).unwrap();
        assert_eq!(d.page_count(), 8);
        for i in (0..8).chain(0..8).chain((0..8).rev()) {
            assert_eq!(d.text(i).text(0, usize::MAX), "Cache");
            assert_eq!(d.page_size(i), SizeF::new(60. + f64::from(i), 40.));
            assert!(!d.render(i, 1., Rect::new(0, 0, 60, 40), None).is_null());
        }
    }
}

#[test]
fn relative_runtime_override_is_rejected_before_thumbnail_is_created() {
    // A separate process has an uninitialized API singleton; assert the
    // configuration error itself, not an incidental missing shared object.
    const CHILD: &str = "LAWN_TEST_RELATIVE_PDF_RUNTIME";
    if std::env::var_os(CHILD).is_some() {
        assert!(
            matches!(Document::open(fixture("sample.pdf")), Err(OpenError::Runtime(m))
            if m.contains("requires an absolute trusted path"))
        );
        return;
    }
    let child_status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "relative_runtime_override_is_rejected_before_thumbnail_is_created",
        ])
        .env(CHILD, "1")
        .env("LAWN_PDFIUM_LIBRARY", "./untrusted.so")
        .status()
        .unwrap();
    assert!(child_status.success());
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("output.png");
    let status = Command::new(env!("CARGO_BIN_EXE_lawn-pdf-thumbnailer"))
        .env("LAWN_PDFIUM_LIBRARY", "./untrusted.so")
        .args([
            fixture("sample.pdf").as_os_str(),
            out.as_os_str(),
            std::ffi::OsStr::new("128"),
        ])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));
    assert!(!out.exists());
}

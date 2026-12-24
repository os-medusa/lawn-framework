// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use lawn_files::{Url, thumbnails::ThumbnailCache};
use lawn_toolkit::{
    base::geometry::Size,
    ui::{
        bitmap::{Bitmap, Format},
        thumbnail_cache::ThumbnailCache as Native,
    },
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
struct Fixture {
    dir: tempfile::TempDir,
    data: PathBuf,
    cache: PathBuf,
    source: PathBuf,
    log: PathBuf,
    script: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("thumbnailers");
        fs::create_dir(&data).unwrap();
        let cache = dir.path().join("cache");
        let source = dir.path().join("red.png");
        png(&source, 300, 150, 0xffff0000);
        let script = dir.path().join("render image");
        let log = dir.path().join("args");
        fs::write(&script,format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nfor last; do :; done\ncp '{}' \"$last\"\n",log.display(),source.display())).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        Self {
            dir,
            data,
            cache,
            source,
            log,
            script,
        }
    }
    fn handler(&self, name: &str, ty: &str, cmd: &str) {
        fs::write(
            self.data.join(format!("{name}.thumbnailer")),
            format!("[Thumbnailer Entry]\nExec={cmd}\nMimeType={ty};\n"),
        )
        .unwrap();
    }
    fn cache(&self) -> ThumbnailCache {
        ThumbnailCache::with_roots(Native::new(&self.cache), vec![self.data.clone()])
    }
    fn path(&self, n: &str) -> PathBuf {
        self.dir.path().join(n)
    }
    fn normal(&self, ty: &str) {
        self.handler(
            "normal",
            ty,
            &format!("\"{}\" -s %s %u literal%% %o", self.script.display()),
        );
    }
}
fn png(path: &Path, w: i32, h: i32, v: u32) {
    let mut bmp = Bitmap::new(w, h, Format::Argb32Premultiplied);
    bmp.fill(v);
    assert!(bmp.save_png(path));
}
fn req() -> Size {
    Size::new(64, 64)
}
#[test]
fn installed_thumbnailer_args_size_uri_and_unpublished_output() {
    let f = Fixture::new();
    f.normal("text/plain");
    let t = f.cache();
    assert!(t.can_thumbnail("text/plain"));
    let p = f.path("a note.txt");
    fs::write(&p, "plain text").unwrap();
    let thumb = t.request_url(&Url::from_local_file(&p), req()).unwrap();
    assert_eq!(thumb.image.size(), Size::new(128, 64));
    assert!(thumb.path.is_none());
    let log = fs::read_to_string(&f.log).unwrap();
    let list = log.lines().collect::<Vec<_>>();
    assert_eq!(list.len(), 5);
    assert_eq!(list[0], "-s");
    assert_eq!(list[1], "128");
    assert!(list[2].ends_with("a%20note.txt"));
    assert_eq!(list[3], "literal%");
    assert!(list[4].ends_with("thumbnail.png"));
    assert!(!f.cache.exists());
}
#[test]
fn bundles_route_to_their_handler_not_ordinary_directories() {
    let f = Fixture::new();
    f.normal("application/x-apple-app");
    let app = f.path("Editor.app");
    fs::create_dir_all(app.join("Contents")).unwrap();
    fs::write(app.join("Contents/Info.plist"), b"<plist><dict/></plist>").unwrap();
    let cache = f.cache();
    assert!(cache.can_thumbnail("application/x-apple-app"));
    let t = cache.request_thumbnail(&app, Size::new(256, 256)).unwrap();
    assert_eq!(t.image.width(), 256);
    assert!(t.path.is_none());
    // An entry produced by another desktop program is visible to the cheap
    // mtime check, independently of our inability to publish such entries.
    use lawn_toolkit::ui::thumbnail_cache::{cache_name, file_uri};
    fs::create_dir_all(f.cache.join("large")).unwrap();
    let existing = f.cache.join("large").join(cache_name(&file_uri(&app)));
    fs::copy(&f.source, existing).unwrap();
    assert!(cache.has_cached_thumbnail(&app, Size::new(256, 256)));
    let folder = f.path("Folder");
    fs::create_dir(&folder).unwrap();
    assert!(cache.request_thumbnail(&folder, req()).is_none());
}
#[test]
fn images_stay_in_process_use_toolkit_cache() {
    let f = Fixture::new();
    f.normal("image/png");
    let cache = f.cache();
    let t = cache.request_thumbnail(&f.source, req()).unwrap();
    assert_eq!(t.image.size(), Size::new(128, 64));
    assert_eq!(t.image.pixel(0, 0), 0xffff0000);
    assert!(!f.log.exists());
    assert!(cache.has_cached_thumbnail(&f.source, req()));
    assert!(!cache.has_cached_thumbnail(&f.source, Size::new(256, 256)));
    assert_eq!(fs::read_dir(f.cache.join("normal")).unwrap().count(), 1);
    assert!(cache.cached_thumbnail(&f.source, req()).is_err());
}
#[test]
fn media_go_straight_to_handler() {
    let f = Fixture::new();
    f.normal("video/mp4;application/pdf");
    let cache = f.cache();
    for n in ["clip.mp4", "document.pdf"] {
        let p = f.path(n);
        png(&p, 40, 40, 0xff0000ff);
        let t = cache.request_thumbnail(&p, req()).unwrap();
        assert_eq!(t.image.size(), Size::new(128, 64));
        assert_eq!(t.image.pixel(0, 0), 0xffff0000);
    }
    assert!(!f.cache.exists());
}
#[test]
fn unsupported_handler_skips_missing_tryexec() {
    let f = Fixture::new();
    fs::write(
        f.data.join("missing.thumbnailer"),
        "[Thumbnailer Entry]\nTryExec=/no/such/bin\nExec=true %i %o\nMimeType=application/json;\n",
    )
    .unwrap();
    let cache = f.cache();
    assert!(!cache.can_thumbnail("application/json"));
    assert!(!cache.can_thumbnail("application/x-test-unknown"));
}
#[test]
fn picks_up_new_handlers() {
    let f = Fixture::new();
    let cache = f.cache();
    assert!(!cache.can_thumbnail("text/markdown"));
    std::thread::sleep(Duration::from_millis(20));
    f.normal("text/markdown");
    std::thread::sleep(Duration::from_millis(3000));
    assert!(cache.can_thumbnail("text/markdown"));
}
// /proc/PID/stat records state, group and start time. Match the process we
// actually spawned, not a reused PID or the command-name parentheses.
#[derive(Debug)]
struct ProcessIdentity {
    pid: u32,
    pgid: u32,
    start: u64,
    state: String,
}
fn process_identity(stat: &str) -> ProcessIdentity {
    let pid = stat.split_once(" (").unwrap().0.parse().unwrap();
    let fields: Vec<_> = stat
        .rsplit_once(") ")
        .unwrap()
        .1
        .split_whitespace()
        .collect();
    ProcessIdentity {
        pid,
        state: fields[0].to_owned(),
        pgid: fields[2].parse().unwrap(),
        start: fields[19].parse().unwrap(),
    }
}
fn assert_generator_group_stopped(wrapper_stat: &Path, child_stat: &Path) {
    let wrapper = process_identity(&fs::read_to_string(wrapper_stat).unwrap());
    let child = process_identity(&fs::read_to_string(child_stat).unwrap());
    // The test intentionally creates the descendant in our private group.
    assert_eq!(wrapper.pgid, wrapper.pid);
    assert_eq!(child.pgid, wrapper.pgid);
    assert_ne!(wrapper.pid, child.pid);
    // SIGKILL is delivered to the group before the wrapper is reaped. The
    // kernel can schedule the grandchild's exit/reparenting a little later.
    // Require disappearance or a terminal state of that exact identity;
    // do not mistake a transient /proc entry (or reused PID) for a survivor.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match fs::read_to_string(format!("/proc/{}/stat", child.pid)) {
            Ok(s) => {
                let observed = process_identity(&s);
                if observed.start != child.start
                    || matches!(observed.state.as_str(), "Z" | "X" | "x")
                {
                    return;
                }
                assert!(
                    Instant::now() < deadline,
                    "spawned decoder still running after group cleanup: {observed:?}"
                );
            }
            // procfs may report ESRCH instead of ENOENT if the task is
            // reaped while the stat file is being read.
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    || e.raw_os_error() == Some(libc::ESRCH) =>
            {
                return;
            }
            Err(e) => panic!("could not verify decoder exit: {e}"),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
#[test]
fn hanging_handler_is_stopped_as_a_group() {
    let f = Fixture::new();
    let wrapper_stat = f.path("wrapper.stat");
    let child_stat = f.path("sleep.stat");
    let script = f.path("wrapper");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\nsleep 63 &\ncat /proc/$$/stat > '{}'\ncat /proc/$!/stat > '{}'\nwait\n",
            wrapper_stat.display(),
            child_stat.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    f.handler("hang", "text/x-csrc", script.to_str().unwrap());
    let src = f.path("source.c");
    fs::write(&src, b"int x;").unwrap();
    let start = Instant::now();
    assert!(f.cache().request_thumbnail(&src, req()).is_none());
    assert!((Duration::from_secs(9)..Duration::from_secs(15)).contains(&start.elapsed()));
    assert_generator_group_stopped(&wrapper_stat, &child_stat);
}
#[test]
fn exited_handler_cannot_leave_its_decoder_running() {
    for exit in [0, 7] {
        let f = Fixture::new();
        let wrapper_stat = f.path("wrapper.stat");
        let child_stat = f.path("sleep.stat");
        let script = f.path("wrapper");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\nsleep 63 &\ncat /proc/$$/stat > '{}'\ncat /proc/$!/stat > '{}'\ncp '{}' \"$1\"\nexit {exit}\n",
                wrapper_stat.display(),
                child_stat.display(),
                f.source.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        f.handler(
            "early-exit",
            "text/x-csrc",
            &format!("{} %o", script.display()),
        );
        let src = f.path("source.c");
        fs::write(&src, b"int x;").unwrap();
        let start = Instant::now();
        assert_eq!(
            f.cache().request_thumbnail(&src, req()).is_some(),
            exit == 0
        );
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "completed wrapper must not wait for timeout"
        );
        assert_generator_group_stopped(&wrapper_stat, &child_stat);
    }
}
#[test]
fn no_false_marker_for_failed_external_generator() {
    let f = Fixture::new();
    f.handler("failure", "text/csv", "false %i %o");
    let p = f.path("table.csv");
    fs::write(&p, b"a,b\n").unwrap();
    assert!(f.cache().request_thumbnail(&p, req()).is_none());
    assert!(!f.cache.exists());
}
#[test]
#[ignore = "requires the separately built Lawn PDF binary + real pinned PDFium: see THUMBNAILS.md"]
fn actual_pdf_descriptor_executes_lawn_pdfium() {
    let f = Fixture::new();
    let descriptor =
        std::env::var_os("LAWN_TEST_PDF_DESCRIPTOR").expect("point at pdf/lawn-pdf.thumbnailer");
    let input =
        std::env::var_os("LAWN_TEST_PDF_FIXTURE").expect("point at pdf/tests/data/sample.pdf");
    fs::copy(descriptor, f.data.join("lawn-pdf.thumbnailer")).unwrap();
    let cache = f.cache();
    assert!(
        cache.can_thumbnail("application/pdf"),
        "place actual lawn-pdf-thumbnailer on PATH"
    );
    let p = f.path("space in two pages.pdf");
    fs::copy(input, &p).unwrap();
    let t = cache.request_thumbnail(&p, req()).unwrap();
    assert_eq!(t.image.size(), Size::new(128, 64));
    assert_eq!(t.image.pixel(4, 4), 0xffff0000);
    assert_eq!(t.image.pixel(120, 55), 0xffffffff);
    assert!(t.path.is_none());
    assert!(!f.cache.exists());
}

#[test]
fn nonregular_handler_output_is_rejected() {
    for mode in ["symlink", "fifo"] {
        let f = Fixture::new();
        let script = f.path("invalid-output");
        let command = if mode == "symlink" {
            format!("ln -s '{}' \"$1\"", f.source.display())
        } else {
            "mkfifo \"$1\"".to_owned()
        };
        fs::write(&script, format!("#!/bin/sh\n{command}\n")).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        f.handler(
            "nonregular",
            "application/pdf",
            &format!("\"{}\" %o", script.display()),
        );
        let p = f.path("document.pdf");
        fs::write(&p, b"synthetic input").unwrap();
        assert!(f.cache().request_thumbnail(&p, req()).is_none());
    }
}

#[cfg(feature = "font-previews")]
fn font_fixture(name: &str, system: &str) -> PathBuf {
    let p = std::env::var_os("LAWN_TEST_FONT_DIR")
        .map(PathBuf::from)
        .map(|dir| dir.join(name))
        .unwrap_or_else(|| PathBuf::from(system));
    assert!(
        p.is_file(),
        "missing required font {name}: run tests/fetch-thumbnail-fonts.sh and set LAWN_TEST_FONT_DIR"
    );
    p
}
#[cfg(feature = "font-previews")]
#[test]
fn fonts_get_a_page_with_their_real_letters_without_a_display() {
    let f = Fixture::new();
    let source = font_fixture(
        "DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    );
    let file = f.path("test.ttf");
    fs::copy(source, &file).unwrap();
    let c = f.cache();
    for mime in ["font/ttf", "font/otf", "font/collection"] {
        assert!(c.can_thumbnail(mime));
    }
    let t = c
        .request_thumbnail(&file, Size::new(256, 256))
        .expect("real toolkit font glyphs");
    let page = t.image;
    assert_eq!(page.size(), Size::new(205, 256));
    assert_eq!(page.pixel(0, 0), 0xfff4f4f6);
    assert_eq!(page.pixel(204, 255), 0xfff4f4f6);
    let (mut left, mut right, mut top, mut bottom) = (205i32, -1i32, 256i32, -1i32);
    let mut solid = false;
    for y in 0..256 {
        for x in 0..205 {
            let value = page.pixel(x, y);
            if value == 0xfff4f4f6 {
                continue;
            }
            solid |= value == 0xff1d1d1f;
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
    }
    assert!(solid);
    assert!((left - (204 - right)).abs() <= 2);
    assert!((top - (255 - bottom)).abs() <= 2);
    let (w, h) = (right - left + 1, bottom - top + 1);
    assert!(w <= 132 && h <= 93 && (w >= 124 || h >= 86), "ink: {w}x{h}");
    // Result pixels are genuine; the pinned Toolkit cannot publish them.
    assert!(t.path.is_none());
    let bad = f.path("fake.ttf");
    fs::write(&bad, b"Not a font.").unwrap();
    assert!(c.request_thumbnail(&bad, Size::new(256, 256)).is_none());
}

#[cfg(feature = "font-previews")]
#[test]
fn script_only_face_is_not_substituted_by_the_pinned_gpui_backend() {
    // GPUI Fast 0.1.24::can_be_primary requires 'm' (with exceptions for two
    // Segoe icon names); never return a different face's Latin ink here.
    let path = font_fixture(
        "NotoNaskhArabic-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoNaskhArabic-Regular.ttf",
    );
    let f = Fixture::new();
    let input = f.path("arabic.ttf");
    fs::copy(path, &input).unwrap();
    let faces = lawn_toolkit::ui::font_file::read_font_faces(&input);
    assert!(!faces[0].covers('m'));
    assert_eq!(faces[0].characters('ء', 'ي', 2).chars().count(), 2);
    assert!(
        f.cache()
            .request_thumbnail(&input, Size::new(256, 256))
            .is_none()
    );
}

# Files thumbnails: verified behavior and Toolkit boundary

The dispatcher uses Lawn Toolkit’s MIME database/detector, bundle reader, image/bitmap decoder, geometry/scaling and `ui::thumbnail_cache::ThumbnailCache`. Standard images use that cache, not another MD5 implementation or PNG writer. External renderers are discovered in XDG priority order, checked with TryExec, and launched as an argument vector (not shell expansion of filenames). The runner uses a fresh temp dir and process group, null stdio, a bounded output read, and a 10-second group timeout. It pins the private group leader with Linux `waitid(WNOWAIT)`, signals the group before reaping on both timeout and early completion, then preserves the known terminal exit status. Cancellation additionally signals only the still-owned leader and bounds caller-side reaping to 250ms (an exceptional detached waiter handles a delayed kernel exit). This requires exclusive ownership/reaping of that Child; helpers that deliberately leave their group or become unsignalable are outside the process-group contract, not a security sandbox. The timeout regression waits for the recorded decoder identity to reach a terminal state or disappear, including procfs ENOENT/ESRCH during reaping. A separate early-exit check covers successful and failed wrappers with lingering group children, and a unit check verifies the own-leader fallback. No real desktop services or third-party media downloads are needed in tests.

## What cannot be promised on the pinned toolkit

`lawn_toolkit::ui::thumbnail_cache::ThumbnailCache::request` may generate, return a cached image, or write a negative marker. It doesn't expose the successful cache-file path. Its per-source Entry, freshness validator and atomic store are private. It accepts neither a generation callback nor an externally rendered bitmap. The Files adapter therefore **does not run the native decoder first on PDFs/media**, stores no external marker, returns the successfully rendered bitmap with path `None`, and may regenerate it on a later request. Native cached path receipts are also `None` rather than a guess. The cheap `has_cached_thumbnail` checks a candidate path derived using public Toolkit flavor, URI and cache-name helpers; it intentionally does not validate PNG content or metadata. `cached_thumbnail` is explicitly unavailable; silently calling `request` there could do work on the UI thread and write a failure.

To close this gap the Toolkit maintainer would have to expose validated non-generating lookup, generator/publish-success and publish-failure operations with current metadata, and a successful-path receipt. This port does not edit that dependency. API tests must not claim the missing external cache-hit/persistence scenarios passed.

The default build has no GPUI dependency. A frontend that already owns a text system may inject the real Toolkit glyph renderer via `with_font_renderer`. For a standalone preview, enable **`font-previews`**: this opt-in lazily obtains a real Linux text system for each font preview alone (so registrations cannot grow without bound across files) from `gpui-fast-platform = 0.1.24` (only `text-system`, no display) and passes it to Lawn Toolkit's `ui::font_bitmap::render_font_glyphs`. No other rasterizer, substitute faces, or GPU/window creation is used. This optional build does compile GPUI and wgpu dependencies even if no graphical session is running.

In a real Linux run with both display variables unset, the Latin DejaVu Sans page passed the original color, dimensions, ink bounds and centering checks. **Not all script-only faces are supported**: `gpui-fast-wgpu 0.1.24`'s `CosmicTextSystemState::can_be_primary` requires a Latin `m` (apart from two Segoe icon names), so the installed Noto Naskh Arabic fixture is rejected by `font_id` even after registration. No other face is silently substituted; the test records this limitation, not the original Arabic-success behavior. Neither this feature nor a caller-supplied renderer can publish an external image into the private cache.

Linux CI: the Files crate needs a Rust/Cargo toolchain suitable for the lockfile, a C/C++ toolchain, pkg-config and ICU development files. Install Fontconfig's runtime for file-face discovery (Debian: `build-essential pkgconf libicu-dev libfontconfig1`). No X/Wayland server, Vulkan device or GPU is required by these text tests. The optional helper uses bash, curl, CA certificates, coreutils, tar and dpkg-deb. It downloads two known Debian font packages into temporary storage, verifies the SHA-256 of the packages **and** the two extracted files, and does not install or redistribute fonts. Both fixtures are required; missing data fails the opt-in test rather than silently skipping it. By default the tests use the standard Debian file locations; `LAWN_TEST_FONT_DIR` directs both tests to the controlled files below (recommended for CI):
```sh
cargo tree --locked -p lawn-files --no-default-features -e normal
export LAWN_TEST_FONT_DIR="$(mktemp -d)"
bash files/tests/fetch-thumbnail-fonts.sh "$LAWN_TEST_FONT_DIR"
env -u DISPLAY -u WAYLAND_DISPLAY cargo test --locked -p lawn-files --features font-previews --test thumbnails
```

## Tests
See [the per-original-case table](docs/thumbnail-tests.tsv). The Files-only suite runs without a native PDF engine. To additionally exercise the **real installed XDG descriptor** from the PDF crate and its PNG output:
```sh
cargo build --locked -p lawn-framework-pdf --bin lawn-pdf-thumbnailer
export PATH="$PWD/target/debug:$PATH"
export LAWN_PDFIUM_LIBRARY=/absolute/path/to/pinned/libpdfium.so
export LAWN_TEST_PDF_DESCRIPTOR="$PWD/pdf/lawn-pdf.thumbnailer"
export LAWN_TEST_PDF_FIXTURE="$PWD/pdf/tests/data/sample.pdf"
cargo test --locked -p lawn-files --test thumbnails -- --include-ignored
```

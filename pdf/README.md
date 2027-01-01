# lawn-framework-pdf

Headless PDF documents and first-page XDG thumbnails. The public geometry, LRU and premultiplied bitmap are Lawn Toolkit types. No GUI loop, GPUI backend, PDF parser, alternate renderer or C++ Cutefish wrapper is required. The engine is the upstream AGG PDFium at **chromium/8158, 99da130a26ad610843d041a509efd8ea68cc05b7**, without V8/XFA. Bindings are generated with rust-bindgen from these exact public headers, not from the current Chromium API.

## Build and run

A distributor can use a system build of that revision exporting the 51 entries in `native/functions.txt`. The **existing libcutefish-pdf.so cannot be substituted**: its linker map hides PDFium. Prefer a package-private library and a trusted absolute filename in `LAWN_PDFIUM_LIBRARY` (read once per process), or install the pinned library on the trusted loader path with the dedicated name `liblawn-pdfium-8158.so`. No generic system fallback is tried. Like any native plugin, it executes code in-process. The symbol check at load time can't identify Chromium's commit; pin the package or use the source recipe. Rust compilation does not fetch or run a native engine.

To build the original source set, obtain the upstream framework/revision and its pinned dependencies outside this Rust repository:
```sh
git clone https://github.com/cutefishos/cutefish-framework /tmp/lawn-pdf-upstream
git -C /tmp/lawn-pdf-upstream checkout --detach 9c61873bfd63350b4d37955f367f7a102866e289
/tmp/lawn-pdf-upstream/scripts/fetch-pdfium.sh
cmake -S pdf/native -B build/pdfium -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DFRAMEWORK_SOURCE=/tmp/lawn-pdf-upstream
cmake --build build/pdfium
# Linux/ELF: confirm only the Rust binding's exact API is exported.
nm -D --defined-only build/pdfium/liblawn-pdfium-8158.so | awk '{print $3}' | LC_ALL=C sort > build/pdfium/actual-symbols
LC_ALL=C sort pdf/native/functions.txt | diff -u - build/pdfium/actual-symbols
export LAWN_PDFIUM_LIBRARY="$PWD/build/pdfium/liblawn-pdfium-8158.so"
cargo generate-lockfile # first checkout only; preserve an existing release lock
cargo test --locked -p lawn-framework-pdf
cargo run --locked -p lawn-framework-pdf --bin lawn-pdf-thumbnailer -- input.pdf output.png 256
```
Native build requirements: C and C++20 compilers, cmake, ninja, pkg-config; the development packages for fontconfig, FreeType, HarfBuzz subset, lcms2, OpenJPEG, JPEG, zlib, ICU (uc), Highway and Abseil. The recipe rejects modified tracked PDFium files and verifies the pinned source inventory plus checksums of all thirteen headers staged by the upstream fetch script. Reuse the upstream dependency revisions and their original notices. Fontconfig is dynamically bound at runtime (`libfontconfig.so.1`); unembedded faces are selected with the charset language and font style. The PDFium license is in `native/PDFium-LICENSE`. No binary is included in git.

Install `lawn-pdf-thumbnailer` on PATH and `lawn-pdf.thumbnailer` under `$XDG_DATA_HOME/thumbnailers/` or the distro’s `share/thumbnailers/`. The freedesktop descriptor accepts local input/output paths and a size (1 through 1024); failure exits 1, success 0.

## API mapping

`Document::open` / `open_with_password` return `Result<Document, OpenError>`: missing/wrong passwords, unreadable files and unavailable engine are distinguished. Use `page_count`, `page_size`, `page_sizes`, `render(page,scale,tile,cancel)`, `text`, `find`, `links`, `outline` and `position`. Coordinates are top-left shown-page points after intrinsic rotation/cropping. Render returns a Lawn `Bitmap<'static>` (null for invalid/cancelled tiles); the toolkit's 256 MiB bitmap limit also applies. A process-wide mutex serializes PDFium calls across documents and threads. A six-page Lawn LRU closes each text page before the page's form notification; pages are released before form/document destruction. Long renders should run off the UI thread. Link actions are data, not navigation or executable commands.

Integration tests exercise the binary, not an emulation; a missing runtime is an explicit failure. Synthetic fixtures in `tests/data` are the original PDF tests' sample/rotation/crop objects; `protected.pdf` is the original password fixture. C++ test sources and font/document behavior: Reion Wong, BSD-3-Clause, upstream commit above. `native/generate-bindings.sh` verifies header hashes before regeneration. The generated ABI is for 64-bit little-endian Linux; 32-bit and big-endian builds need regenerated layout assertions/pixel-format verification.

See [PORT.md](PORT.md) for the exact test mapping and platform limits. Fontconfig header permission notice: [native/Fontconfig-LICENSE](native/Fontconfig-LICENSE).

### Linux packaging notes

Install an existing Rust/Cargo toolchain supporting this workspace's lockfile and edition. Native package names:

* Arch/Medusa: `base-devel git curl cmake ninja pkgconf fontconfig freetype2 harfbuzz lcms2 openjpeg2 libjpeg-turbo zlib icu highway abseil-cpp`. The `harfbuzz` package supplies `harfbuzz-subset`; [Arch package](https://archlinux.org/packages/extra/x86_64/harfbuzz/). No Qt, KDE, V8 or X11/Wayland session is needed for PDF rendering.
* Debian 13/Trixie: `build-essential git curl ca-certificates cmake ninja-build pkgconf libfontconfig-dev libfreetype-dev libharfbuzz-dev liblcms2-dev libopenjp2-7-dev libjpeg62-turbo-dev zlib1g-dev libicu-dev libhwy-dev libabsl-dev`. These are native build inputs; install the runtime libraries and at least one SFNT font (e.g., `fonts-dejavu-core`) on the target. [Harfbuzz development package](https://packages.debian.org/trixie/libharfbuzz-dev).

For packaging, build Rust with `cargo build --release --locked -p lawn-framework-pdf` and CMake with `-DCMAKE_INSTALL_PREFIX=/usr`. Stage them without mutating the system:
```sh
stage="$PWD/pkg-root"
DESTDIR="$stage" cmake --install build/pdfium
install -Dm755 target/release/lawn-pdf-thumbnailer "$stage/usr/bin/lawn-pdf-thumbnailer"
install -Dm644 pdf/lawn-pdf.thumbnailer "$stage/usr/share/thumbnailers/lawn-pdf.thumbnailer"
```
The engine is a **native build dependency/runtime**, not a second Rust engine. The CMake install stages the engine and bundled-source notices under `share/licenses/lawn-pdfium-8158`. If distributing PDFium binaries, carry all of PDFium's and its bundled dependencies' applicable license notices from the pinned checkout as well as those for the distro dependencies. The Rust port retains its upstream BSD-3-Clause notices; `native/PDFium-LICENSE` is not a license for all third-party components. The native CMake install does not assemble license notices for the CLI’s linked Rust dependencies. Distribution packagers must account separately for the resolved Cargo dependency notices, including Lawn Toolkit and its dependencies. The staged smoke test verifies behavior, not completeness of a distribution’s legal notices.

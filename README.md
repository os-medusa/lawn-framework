# Lawn Framework

Rust port of Cutefish Framework for Medusa OS Linux, alongside [Lawn Toolkit](https://github.com/os-medusa/lawn-toolkit). The [coverage matrix](docs/port-status.md) tracks actual upstream modules and tests, including what is still missing. This project does not replace system services and is not yet a complete port.

## Crates and tested scope

| Crate | What it provides | Evidence |
| --- | --- | --- |
| [lawn-clients](clients/README.md) | Eleven service groups: Accounts, Appearance, audio/PipeWire, BlueZ, display, fprint, NetworkManager, PackageKit, PowerProfiles, TimeDate and UPower. The wire keeps the original service, interface, object and method names. | [173 original scenarios](docs/port-status.md#original-tests), [NetworkManager](clients/networkmanager/PORT.md), [audio](clients/audio/README.md), [PackageKit](clients/packagekit/PORT.md) |
| [lawn-files](files/README.md) | Byte-preserving paths, listings/search, file tasks, trash, volumes, MIME and XDG thumbnails. | [91 original scenarios](files/docs/upstream-tests.tsv), [file safety](files/docs/files-safety.md), [cache/text limitations](files/THUMBNAILS.md) |
| [lawn-framework-pdf](pdf/README.md) | Headless document access, text, links, outline, tiled rendering and a thumbnailer. Uses actual PDFium chromium/8158, not a Rust PDF engine. | [11 original scenarios](pdf/PORT.md), plus supplemental native and packaging checks |
| lawn-framework-common | Original gettext domain, 23 unchanged catalogs, and a small worker-to-owner-loop adapter built on the Lawn Toolkit loop. | [Shared tests](common/tests) |

This is a Rust API, not a C++ ABI shim. The [module-by-module and case-by-case matrix](docs/port-status.md) separates direct fixtures, grouped coverage, partial scenarios and external blockers. See the [final locked test counts and limitations](docs/verification/final.md). A green workspace does not prove hardware, desktop-daemon or policy parity.

## Build and verify

Use Rust stable with Cargo (2024 edition), a Linux C toolchain, pkg-config, ICU development headers and a D-Bus daemon for isolated private test sessions. The PDF crate’s test suite needs the [pinned native build](pdf/README.md#build-and-run). Cargo must have read access to the private sibling repository `os-medusa/lawn-toolkit`; use your normal Git credential helper, never a token in Cargo.toml. The dependency follows Toolkit's `main` branch and the locally generated Cargo.lock records an exact revision for reproducible locked builds. Generate it before locked commands; for subsequent developer updates run `cargo update -p lawn-toolkit`. Package builds retain their generated lock as an exact build input; don't regenerate it during compilation. Toolkit's default GPUI feature is disabled. Framework service/object/interface names and gettext domains remain their upstream names.

```sh
# Build the pinned PDFium runtime as in pdf/README.md first.
export LAWN_PDFIUM_LIBRARY="$PWD/build/pdfium/liblawn-pdfium-8158.so"
CARGO_NET_GIT_FETCH_WITH_CLI=true cargo generate-lockfile
CARGO_NET_GIT_FETCH_WITH_CLI=true cargo test --workspace --locked
cargo tree --workspace --locked -e features
python3 scripts/port-inventory.py /path/to/cutefish-framework --check
# Optional: compile the preserved translations into a staging directory with GNU gettext
scripts/compile-catalogs.sh "$PWD/target/locale"
```

A CI checkout token for this repository alone cannot read the private sibling. Supply an independent read-only credential scoped to the Toolkit dependency, in trusted jobs only; no credential is stored in this repository. Tests must never send requests to real system services or require a privileged installation.

## License

Ported from [cutefishos/cutefish-framework](https://github.com/cutefishos/cutefish-framework/tree/9c61873bfd63350b4d37955f367f7a102866e289); the original upstream copyright and BSD-3-Clause terms remain in [LICENSE](LICENSE). Historical file-level notices are retained in [SOURCE-NOTICES.txt](SOURCE-NOTICES.txt), with their original source paths. Those notices do not attribute the new Rust implementation to the upstream author. Lawn is independently maintained. Third-party libraries remain subject to their respective licenses.

See [test isolation and CI setup](docs/testing.md) for the precise test boundaries.

On Linux hosts that forbid Unix listeners, these service tests can run over explicit fake D-Bus peers: `LAWN_TEST_PEER=1 cargo test --workspace --locked`. Run without this flag on a host capable of a fresh private broker. No command here installs packages, changes profiles or user accounts, or adjusts the actual clock.

The display client, display types and output model also retain their source-specific © 2018 The Chromium Authors notices. The [Chromium license](LICENSES/Chromium-BSD-3-Clause.txt) is preserved from the reference Chromium revision 7acd40ddefff49c9d36144999aafdbb674dbd07a.

For the exact test boundaries, including the four deliberately failing MIME regression tests, see [isolation and known limitations](docs/verification/limits.md). The Linux build needs the system shared-mime-info database for its original MIME fixtures. File names and raw system D-Bus identifiers are preserved; as in the upstream, they are not translated into “Lawn” names.

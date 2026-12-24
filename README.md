# Lawn Framework

Rust port of Cutefish Framework for Medusa OS Linux, alongside [Lawn Toolkit](https://github.com/os-medusa/lawn-toolkit). The [coverage matrix](docs/port-status.md) tracks actual upstream modules and tests, including what is still missing. This project does not replace system services and is not yet a complete port.

## Published coverage

All eleven upstream client groups have Rust implementations. This is **not** a claim of full parity or a C++ ABI replacement. The [original module/test matrix](docs/port-status.md) and [NetworkManager wire-model crosswalk](clients/networkmanager/PORT.md) distinguish verified scenarios, consolidated or model-only tests and open behavior. See also [system-service clients](clients/PORTING.md), [PackageKit transaction ownership](clients/packagekit/PORT.md), [audio/native PipeWire](clients/audio/README.md), [BlueZ](clients/bluez/PORTING.md) and [display](clients/display/README.md). Files is included; PDF is not part of this checkpoint. See the [Files module inventory](files/docs/upstream-modules.tsv), [91 original Files cases](files/docs/upstream-tests.tsv), [task semantics](files/docs/task.md), [volumes](files/docs/volume.md) and [thumbnail cache boundary](files/THUMBNAILS.md). Files uses the pinned Toolkit’s MIME, event loop and locale APIs; building Files requires the ICU development files (e.g. libicu-dev).

## Build and verify

Use Rust stable with Cargo (2024 edition), a Linux C toolchain, pkg-config and a D-Bus daemon for private test sessions. Cargo must have read access to the private sibling repository `os-medusa/lawn-toolkit`; use your normal Git credential helper, never a token in Cargo.toml. The dependency is pinned by its full Git revision; Toolkit's default GPUI feature is disabled. Framework service/object/interface names and gettext domains remain their upstream names.

```sh
CARGO_NET_GIT_FETCH_WITH_CLI=true cargo test --workspace --locked
cargo tree --workspace -e features
python3 scripts/port-inventory.py /path/to/cutefish-framework --check
# Optional: compile the preserved translations into a staging directory with GNU gettext
scripts/compile-catalogs.sh "$PWD/target/locale"
```

A CI checkout token for this repository alone cannot read the private sibling. Supply an independent read-only credential scoped to the Toolkit dependency, in trusted jobs only; no credential is stored in this repository. Tests must never send requests to real system services or require a privileged installation.

## License

Ported from [cutefishos/cutefish-framework](https://github.com/cutefishos/cutefish-framework/tree/9c61873bfd63350b4d37955f367f7a102866e289); original copyright 2026 Reion Wong, BSD-3-Clause. See [LICENSE](LICENSE). Lawn is independently maintained. Third-party libraries remain subject to their respective licenses.

See [test isolation and CI setup](docs/testing.md) for the precise test boundaries.

On Linux hosts that forbid Unix listeners, these service tests can run over explicit fake D-Bus peers: `LAWN_TEST_PEER=1 cargo test --workspace --locked`. Run without this flag on a host capable of a fresh private broker. No command here installs packages, changes profiles or user accounts, or adjusts the actual clock.

The display client, display types and output model also retain their source-specific © 2018 The Chromium Authors notices. The [Chromium license](LICENSES/Chromium-BSD-3-Clause.txt) is preserved from the reference Chromium revision 7acd40ddefff49c9d36144999aafdbb674dbd07a.

For the exact test boundaries, including the four deliberately failing MIME regression tests, see [isolation and known limitations](docs/verification/limits.md). The Linux build needs the system shared-mime-info database for its original MIME fixtures. File names and raw system D-Bus identifiers are preserved; as in the upstream, they are not translated into “Lawn” names.

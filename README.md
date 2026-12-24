# Lawn Framework

Rust port of Cutefish Framework for Medusa OS Linux, alongside [Lawn Toolkit](https://github.com/os-medusa/lawn-toolkit). The [coverage matrix](docs/port-status.md) tracks actual upstream modules and tests, including what is still missing. This project does not replace system services and is not yet a complete port.

## Published coverage

This stage exposes the original time/date and power-profile clients, plus the framework's own gettext domain. The six corresponding upstream client regression cases were exercised over paired D-Bus connections to fake services. A broker/hardware/polkit result is not implied. Other client groups, Files and PDF are not part of this snapshot. See the matrix for each original module and test.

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

In the cloud test environment, all six client tests plus two common tests passed; the original Russian catalog was exercised by a separate process. On a restricted Linux host without Unix listener permission, run `LAWN_TEST_PEER=1 cargo test --workspace --locked` for this stage. Run without this flag on a host capable of a fresh private broker.

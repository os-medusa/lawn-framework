# Verification and isolation

The original test inventory is generated from the pinned upstream Git tree. Each row in [port-status.md](port-status.md) is keyed by the C++ path plus (for a test) the suite and case name. A newly added regression is useful but does not automatically cover an upstream case.

## Reproduce a release

1. Check out a published commit on Linux. Verify that Toolkit main is accessible. For a new developer build, run `CARGO_NET_GIT_FETCH_WITH_CLI=true cargo generate-lockfile` once; for release replay, restore the original generated Cargo.lock instead.
2. Run `CARGO_NET_GIT_FETCH_WITH_CLI=true cargo test --workspace --locked`. No root access is required; do not run the tests with sudo.
3. Run `cargo tree --workspace --locked -e features`. The default library path must not activate GPUI or a desktop renderer.
4. If packaging translations, run `scripts/compile-catalogs.sh "$PWD/target/locale"` with GNU gettext installed. The original catalog name is always `cutefish-framework.mo`, independent of the application domain.
5. To audit the matrix, check out the upstream revision in a separate directory and run `python3 scripts/port-inventory.py /path/to/cutefish-framework --check`. It reads committed Git objects, not uncommitted changes there.
6. CI checks out Toolkit main once, resolves Cargo.lock against that exact checkout, and verifies the resulting SHA before locked compilation. No dependency is vendored and no credentials are persisted. Do not use a fork or weaken repository visibility to make CI pass.

## What each result proves

* A pure data test proves the listed state or transformation with that input, not a daemon interaction.
* A paired D-Bus fixture exercises wire encoding, property calls and subscriptions but cannot itself establish correct behavior for bus-name routing, bus activation, service disappearance or replacement. The inventory must distinguish it from an actual private broker.
* A private test broker uses a fresh temporary socket and no service activation directories. Test clients receive its explicit address. Tests must never fall back to the user's system/session bus.
* Tests that require a graphical session, live hardware or other host capabilities must be marked unverified if not exercised. No live hardware test or install is implied by a green cloud build.

## Independent review regressions

The TimeDate tests verify a failed setter logs even without a callback and that an absent bus cannot retain the caller. In the PowerProfiles test a separate property marker establishes that the daemon echo has been delivered before asserting exactly one change. Two additional PackageKit fixtures replace the owner between path creation and attachment, and remove the owner after an accepted operation. Completion must occur exactly once and a replacement process must not receive operations for an old path. None of these fixtures connects to actual hardware or system daemons.

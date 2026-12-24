# Original port baseline verification

Baseline: commit `9d71b3bf5de7b4640ccc3a94bc4f15a5cbe1e3df`. The subsequent thumbnail process-group fix adds two supplemental Rust checks (early-exit descendants and cancellation fallback); its hosted workflow is separate evidence and does not change the 275 original-case inventory or the historic counts below.

Linux x86_64; Rust 1.100.1; pinned Lawn Toolkit Git source. Default build uses no GPUI Fast. No privileged services, real mounts or real hardware were used. The shared library was a genuine locally built, stripped Release of PDFium chromium/8158; no display environment was provided.

| Run | Passed | Ignored | Additional passing tests beyond default |
| --- | ---: | ---: | ---: |
| Full, locked workspace | 253 | 5 | base |
| Same snapshot, native PipeWire clients library | 118 | 1 | 5 |
| Files text-system opt-in with real font/PDF fixtures | 12 | 0 | 3 |
| Final workspace-built PDF CLI, XDG descriptor → PNG pixel check | 1 | 0 | 0 after the opt-in row |

The five additional native cases and three additional thumbnail cases do not overlap one another. Do not add suite totals: the optional runs re-exercise existing fixtures. One PDF test executes itself in a child process to isolate the dynamic loader. The child’s additional Cargo-style summary is not counted as a separate top-level case. The native null-sink private-daemon case could not open a Unix listener in this cloud sandbox. Four default MIME tests retain failing upstream expectations; the fifth ignored default case (the XDG/PDF check) was separately executed successfully.

Commands used the checked-in lockfile: `LAWN_TEST_PEER=1 cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked --no-deps -- -D warnings`, and `cargo tree --workspace --locked -e features`. The default feature graph did not enable GPUI Fast. See [Files limits](limits.md), [font fixtures](../../files/THUMBNAILS.md), [native build/test evidence](../../pdf/PORT.md), [audio checks](../../clients/audio/README.md) and [original test matrix](../port-status.md). Hosted CI still needs an independent read-only credential for the private Toolkit; local results do not imply a successful hosted run.

## Default test targets

| Target | Passed | Ignored |
| --- | ---: | ---: |
| `lawn-clients: unittests lib.rs` | 113 | 0 |
| `lawn-clients: tests/accounts.rs` | 1 | 0 |
| `lawn-clients: tests/appearance.rs` | 1 | 0 |
| `lawn-clients: tests/fprint.rs` | 4 | 0 |
| `lawn-clients: tests/packagekit.rs` | 22 | 0 |
| `lawn-clients: tests/time_power.rs` | 8 | 0 |
| `lawn-clients: tests/upower.rs` | 3 | 0 |
| `lawn-files: unittests src/lib.rs` | 5 | 0 |
| `lawn-files: tests/applications_folder.rs` | 2 | 0 |
| `lawn-files: tests/fileops.rs` | 13 | 0 |
| `lawn-files: tests/files.rs` | 7 | 0 |
| `lawn-files: tests/mime_contract.rs` | 1 | 1 |
| `lawn-files: tests/mime_regressions.rs` | 3 | 3 |
| `lawn-files: tests/models.rs` | 10 | 0 |
| `lawn-files: tests/task.rs` | 20 | 0 |
| `lawn-files: tests/thumbnails.rs` | 9 | 1 |
| `lawn-files: tests/upstream_contract.rs` | 7 | 0 |
| `lawn-files: tests/volumes.rs` | 4 | 0 |
| `lawn-framework-common: tests/delivery.rs` | 2 | 0 |
| `lawn-framework-common: tests/domain.rs` | 1 | 0 |
| `lawn-framework-common: tests/russian.rs` | 1 | 0 |
| `lawn-framework-pdf: unittests src/lib.rs` | 2 | 0 |
| `lawn-framework-pdf: tests/document.rs` | 14 | 0 |

## Original-case coverage

| Area | Direct | Grouped | Partial | Blocked | Unmapped |
| --- | ---: | ---: | ---: | ---: | ---: |
| Clients | 71 | 91 | 10 | 1 | 0 |
| Files | 36 | 43 | 8 | 4 | 0 |
| PDF | 11 | 0 | 0 | 0 | 0 |
| **Total (275)** | **118** | **134** | **18** | **5** | **0** |

Direct and grouped cases assert behavior at their stated isolation boundary; grouped does not imply assertion-for-assertion identity or live-daemon parity.

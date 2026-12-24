# Headless client contract matrix

Upstream: `cutefishos/cutefish-framework@9c61873bfd63350b4d37955f367f7a102866e289`. Rust toolkit dependency: `os-medusa/lawn-toolkit@05facb22b33c24c1bb4f5f166d25b420b448a989`. Table rows below cover the six clients that share the local event-loop delivery helper. Counts are upstream GoogleTest cases vs Rust test functions, not an assertion-by-assertion equivalence claim.

| Group | Upstream | Rust | What is exercised |
| --- | ---: | ---: | --- |
| timedate | 2 | 2 | Initial GetAll, PropertiesChanged, interactive SetNTP, SetTimezone updates before a signal, remote error text and unchanged time zone on failure. |
| powerprofiles | 4 | 4 | Ordered profile names from aa{sv}, optimistic profile choice and unknown-name guard, reread after refusal, daemon-driven list/degraded signals. |
| UPower | 10 | 3 | Service aggregate and triggers, power-source-triggered refresh, absent battery, display-device fallback (present/absent), per-loop weak sharing, thresholds and rejection, rate/charge history and missing device. Cases share fake setup; these are three functions, not ten. |
| fprint | 12 | 4 | Reader/default-device lookup, absent manager/device, sorted fingers, empty-print error, remove and occupied reader, enrollment progress/hints/success, permission refusal/occupied/error, duplicate/full/disconnected outcomes, stop/release on cancel and drop. |
| accounts | 9 (5 manager/user, 4 pictures) | 2 (1 integration, 1 pictures unit) | Caching/identity, service list and notifications, optimistic update and refusal, create/delete and errors; preset order/filter, none/random pick, stable color. |
| appearance | 0 | 1 | Unavailable defaults, immediate GetAll, changed-signal reload, fixed font cached without a daemon signal, wallpaper folder lookup and notifications. |

**Rust API differences:** pass the local `EventLoop` and keep `Rc` models/subscriptions alive. Read models return owned strings/vectors or borrow guards rather than C++ references. UPower device history is a cancellable future yielding `Option<Vec<HistorySample>>`; threshold writes return a future with the original D-Bus error. Preset selection returns an optional path rather than an empty string. Constructors taking explicit connections do not consult the real system bus. These are Rust source APIs, not ABI-compatible C++ symbols.

**Limits:** In-memory peer tests exercise D-Bus bodies, properties, server dispatch, errors and signals but not bus-daemon routing or competing well-known owners. Full daemon-mode coverage requires `dbus-daemon` and permission to bind a private Unix socket. These tests never power real hardware, create OS users, change the host time, or invoke actual polkit. There is no timeout-driven, owner-restart or policy-agent validation for all six clients on a real desktop. The aggregate status is not evidence of parity for unrelated NetworkManager, display, audio, BlueZ, or PackageKit modules.

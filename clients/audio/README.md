# Audio client

The always-available Rust model converts between linear PipeWire gain and cubic mixer levels, keeps channel balance, filters monitor/dummy nodes, resolves defaults and links, and exposes card routing and peak-envelope data.

Enable `lawn-clients/native-audio` for the **native PipeWire** backend. Its build requires pkg-config, libclang, libpipewire-0.3 and libspa-0.2 development headers. It does not use PulseAudio, invoke shell commands, start WirePlumber, or open audio devices on import.

- `Session::new(remote)`: drive `dispatch(timeout)` on the creating thread. Connection attempts are spaced one second apart. `Session::backend()` returns the live backend if connected. Read snapshots after dispatch; do not run a blocking dispatch on a rendering thread. An event-driven integration watches `Backend::readiness_fd()` for level-triggered readability and calls `Session::dispatch(Duration::ZERO)` on that same thread. While disconnected, arm a one-shot timer for `Session::retry_at()` instead; retry only when due. Remove the previous watch when disconnected or before dropping/replacing a backend (even if a watcher duplicated its fd), and register a new one after reconnection. Do not read from or close the native loop descriptor yourself. No periodic audio polling is needed.
- `Backend::connect(Some(remote_name))`: explicit one-shot connection. Registry observations cover sinks, sources, cards, playback/capture streams, links, the default metadata store, node properties, current profiles and routes.
- Mute, volume, profile/port selection, defaults and moving streams submit PipeWire operations. Successful submission does not guarantee that the daemon/session manager applied the change: continue dispatching, handle errors, and consume the authoritative snapshot. Controls are selected by ID from the current snapshot, not persisted across reconnects.
- `monitor(id)`: opt in to a target-bound, mono 48 kHz peak meter. It reports a level; it does not store samples or fall back to another target.
- `clients/audio/test-private.sh`: run the private null-sink integration test with an isolated runtime directory, no hardware enumeration, microphone source, or session manager. The normal Rust unit tests supply model data, SPA objects, and a local native SPA event loop (no daemon or audio device). The private-daemon fixture also exercises real readiness-based dispatch and an injected disconnect/reconnect transition.

## Scope

The Rust API is not a C++ ABI. `Session::shared()` shares a session on the calling event-loop thread until its last owner drops it. `Session::model(kind)` and `Backend::model(kind)` retain UI row order (initial IDs, then arrival order) and emit Lawn Toolkit row/data/default signals on dispatch. A snapshot returned earlier remains a value and will not mutate when a device is removed. Session-model notifications are coalesced within one dispatch, not emitted once per raw callback. Physical hardware has not been accessed.

## Upstream regression scenarios

The following is a behavior and evidence matrix, not a count of 13 daemon tests passed. **Private daemon** refers to the opt-in script above. A sandbox without permission to bind an AF_UNIX socket cannot run it. Native fixtures use only a null sink and intentionally do not start a policy manager or capture real audio.

| Upstream AudioTest | Rust evidence and outstanding scope |
|---|---|
| VolumeScale | `scale_and_balance`: nonlinear conversion, NaN, clamping, relative levels, raising silent channels. |
| ParseProperties | `parse_properties_from_real_spa_pod_bytes`, `spa_per_channel_precedes_scalar_in_both_orders`: tagged SPA Props, exact stereo channel map, scalar precedence, nonfinite values, names and absent card. |
| ParseProfilesAndRoutes | `profile_choice_is_deduplicated_and_availability_preserved` and `card_routes_are_filtered_and_profile_change_invalidates_active_route`: profile selection, direction/device/profile filtering, active route invalidation. |
| DiscoveryAndModels | `discovery_and_models_filter_by_class_and_sort_initial_rows`, `filters_internal_and_dummy`. Native discovery of a virtual sink is included in the private-daemon fixture. |
| VolumeAndMute | `scale_and_balance`, plus private-daemon setting/reading back volume, mute, stereo channels, relative balance, and rejecting invalid channel requests. No physical or input-device writes were tested. |
| ExternalChanges | Toolkit model data notification unit fixture; private daemon uses a second independent client to change volume/mute and waits for the first to observe them. |
| DefaultDevices | Model and registry tests follow actual default node names and removal. Native metadata writes select configured sink/source; WirePlumber policy promotion into the current default is not daemon-tested here. |
| Hotplug | `hotplug_defaults_external_data_and_reused_id_notify` verifies row lifecycle, order, serial reuse, changes. Private-daemon fixture creates and drops an ephemeral adapter; replacement default chosen by a policy manager is not exercised. |
| HardwareRoutes | Native Device listeners/writes and saved route/profile PODs implemented; synthetic card/route fixtures exercise selection/invalidation, no actual or exported mock hardware-card transaction run. |
| StreamRouting | `defaults_and_streams_are_directional` checks matching playback/sink and link removal. Native set-target metadata and bulk switching implemented; actual WirePlumber relink, stream mute/level, and capture routing not validated end to end. |
| Monitor | `peak_meter_decay_and_invalid_numbers` runs supplied numerical samples. Native target-serial stream, sink/mic policy, bounds-checked Float32 reads implemented. No live capture, playback or generated test tone used. |
| Reconnect | `Session` clears its backend/snapshot on disconnection and spaces retries one second apart. An actual stop/restart with a live monitor has not been run in the socket-restricted environment. |
| LastBackendComesAndGoes | `last_shared_session_releases_and_comes_back_without_connecting` verifies weak reuse and drop over five cycles. Private daemon also opens, enumerates and drops a fresh native backend five times; no leak measurement. |

No equality with the upstream suite is inferred for unverified policy behavior, capture or persistence. Native dispatch must continue while waiting for asynchronous acknowledgments. Running only the default feature set does not build the native backend.

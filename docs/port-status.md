# Port status

[Upstream snapshot](https://github.com/cutefishos/cutefish-framework/tree/9c61873bfd63350b4d37955f367f7a102866e289) · [Lawn Toolkit snapshot](https://github.com/os-medusa/lawn-toolkit/tree/05facb22b33c24c1bb4f5f166d25b420b448a989)

This is a Rust port, not a binary-compatible C++ library. A green build is not a claim of behavioral parity. An upstream test is marked verified only when a corresponding Rust test has actually run, not merely when a similarly named test exists. Not verified includes unfinished local drafts.

## Shared base and known boundaries

* Use Lawn Toolkit’s existing D-Bus, signals, event loop, file/MIME, settings, image and gettext APIs. No replacement toolkit is distributed here.
* The original gettext domain is `cutefish-framework`. All 23 upstream .po catalogs and the .pot are preserved, not renamed.
* Files thumbnails must preserve external XDG thumbnailer fallback, cache keys, freshness and failures. The pinned Toolkit’s high-level decode-on-demand interface does not expose independent cache lookup/store or a generator callback; decoding a non-image first can record a failure before a PDF generator runs. Do not add a duplicate cache or count this as ported without real descriptor/fixture tests.
* The PDF backend requires genuine PDFium. Decoder support, system font lookup, encrypted documents and headless thumbnailer integration need separate original test evidence; neither an arbitrary PDF renderer nor a newer PDFium build alone establishes parity.

## Source modules

| Upstream module | Paired header/source | Status | Evidence or gap |
|---|---|---|---|
| `clients/accounts/account_picture` | account_picture.cpp, account_picture.h | Filesystem fixture tested | clients/accounts/account_picture.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `clients/accounts/accounts_manager` | accounts_manager.cpp, accounts_manager.h | Peer-tested client surface | clients/accounts/accounts_manager.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `clients/accounts/user_account` | user_account.cpp, user_account.h | Peer-tested client surface | clients/accounts/user_account.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `clients/appearance/appearance` | appearance.cpp, appearance.h | Peer-tested client surface | clients/appearance/mod.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `clients/audio/audio_model` | audio_model.cpp, audio_model.h | Model/notification fixtures tested | clients/audio/model.rs; see clients/audio/README.md for explicit hardware/policy gaps. |
| `clients/audio/audio_object` | audio_object.cpp, audio_object.h | Typed SPA and model fixtures tested | clients/audio/mod.rs; see clients/audio/README.md for explicit hardware/policy gaps. |
| `clients/audio/backend` | backend.cpp, backend.h | Native feature compiled; private daemon runtime blocked on cloud | clients/audio/native.rs; see clients/audio/README.md for explicit hardware/policy gaps. |
| `clients/audio/volume_monitor` | volume_monitor.cpp, volume_monitor.h | Native stream compiled; only envelope fixture tested | clients/audio/monitor.rs; see clients/audio/README.md for explicit hardware/policy gaps. |
| `clients/bluez/bluetooth_object` | bluetooth_object.cpp, bluetooth_object.h | Peer-tested surface | clients/bluez/object.rs and clients/bluez/mod.rs. Object and owner lifetime, signal delivery, stable model snapshots. See clients/bluez/PORTING.md; real broker, hardware and notifications not verified. |
| `clients/bluez/devices_model` | devices_model.cpp, devices_model.h | Peer-tested surface | clients/bluez/object.rs and clients/bluez/mod.rs. Object and owner lifetime, signal delivery, stable model snapshots. See clients/bluez/PORTING.md; real broker, hardware and notifications not verified. |
| `clients/bluez/manager` | manager.cpp, manager.h | Peer-tested surface | clients/bluez/mod.rs and clients/bluez/mod.rs. Object and owner lifetime, signal delivery, stable model snapshots. See clients/bluez/PORTING.md; real broker, hardware and notifications not verified. |
| `clients/display/display_client` | display_client.cpp, display_client.h | Private D-Bus protocol tested | clients/display/mod.rs; see clients/display/README.md. |
| `clients/display/display_types` | display_types.h | Exact wire signatures and C++ tuple decoding tested | clients/display/types.rs; see clients/display/README.md. |
| `clients/display/night_light` | night_light.cpp, night_light.h | Implemented; settings daemon not live-tested | clients/display/mod.rs; see clients/display/README.md. |
| `clients/display/output_model` | output_model.cpp, output_model.h | 11 upstream draft/model scenarios tested | clients/display/output.rs; see clients/display/README.md. |
| `clients/display/screen` | screen.cpp, screen.h | Implemented; controller integration partial | clients/display/screen.rs; see clients/display/README.md. |
| `clients/fprint/device_session` | device_session.cpp, device_session.h | Peer-tested client surface | clients/fprint/mod.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `clients/fprint/fingerprint_enrollment` | fingerprint_enrollment.cpp, fingerprint_enrollment.h | Peer-tested client surface | clients/fprint/enrollment.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `clients/fprint/fingerprint_finger` | fingerprint_finger.cpp, fingerprint_finger.h | Peer-tested client surface | clients/fprint/mod.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `clients/fprint/fingerprint_reader` | fingerprint_reader.cpp, fingerprint_reader.h | Peer-tested client surface | clients/fprint/reader.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `clients/networkmanager/client` | client.cpp, client.h | Partially ported, isolated wire tests | clients/networkmanager/mod.rs + monitor.rs: owner-scoped snapshot, restart/retry, weak per-loop shared access, queued pre-ready scans and signals. Rust uses coalesced snapshots rather than an incremental property cache. |
| `clients/networkmanager/connections` | connections.cpp, connections.h | Private wire view test | clients/networkmanager/connections.rs + mod.rs: optimistic pending fields, default values, owner resets, and complete profile roundtrip. |
| `clients/networkmanager/handler` | handler.cpp, handler.h | Partially ported, isolated wire tests | clients/networkmanager/actions.rs, lifecycle.rs, vpn_editor.rs and vpn_files.rs; controller-aware removal checks owned bridge/bond ports. See PORT.md. |
| `clients/networkmanager/hotspot` | hotspot.cpp, hotspot.h | Isolated wire tests | clients/networkmanager/lifecycle.rs and actions.rs: capability/permission, name, reuse, failure and disappearance. |
| `clients/networkmanager/inet` | inet.cpp, inet.h | Fixture tests | clients/networkmanager/ip.rs and wireguard.rs: family parsing and valid network prefixes. |
| `clients/networkmanager/ip_utils` | ip_utils.cpp, ip_utils.h | Fixture tests | clients/networkmanager/ip.rs, actions.rs: preserved methods, DNS formats, unknown keys, additional addresses. |
| `clients/networkmanager/network_model` | network_model.cpp, network_model.h | Synthetic snapshots and wire tests | clients/networkmanager/model.rs and ap_history.rs: stable rows, AP aging, aliases, VPN states, live IP/MAC/DNS. |
| `clients/networkmanager/secret_reader` | secret_reader.cpp, secret_reader.h | Isolated wire tests | clients/networkmanager/secret_reader.rs: cold activation pinned to actual sender, prompt dismissal, allowed items after rejected unlock, session close. |
| `clients/networkmanager/text` | text.cpp, text.h | Partial rust equivalents | clients/networkmanager/Rust strings, wifi.rs UTF-8 handling, UUID provided by Lawn Toolkit; no C++ text facade. |
| `clients/networkmanager/types` | types.h | Native Rust types | clients/networkmanager/mod.rs, ip.rs, schema.rs, model.rs, wifi.rs; typed public Rust API, no C++ ABI. |
| `clients/networkmanager/variants` | variants.cpp, variants.h | Native typed dictionaries tested | clients/networkmanager/mod.rs and ip.rs; actual a{sa{sv}}/a{ss} and scoped profiles, no parallel serializer. |
| `clients/networkmanager/vpn_schema` | vpn_schema.cpp, vpn_schema.h | Schema fixture tests | clients/networkmanager/schema.rs and schema_data.rs: 269 original fields, 11 VPN kinds; Russian original catalog test covers display/validation and preserves raw schema keys. |
| `clients/networkmanager/vpn_utils` | vpn_utils.cpp, vpn_utils.h | Fixtures and isolated wire tests | clients/networkmanager/vpn.rs, vpn_editor.rs, wireguard.rs and vpn_files.rs: plugin descriptors, forms, encrypted-tunnel configuration as data, failure mapping. |
| `clients/networkmanager/wifi_utils` | wifi_utils.cpp, wifi_utils.h | Synthetic fixture tests, partial runtime | clients/networkmanager/wifi.rs + wifi_scan.rs, including offline nested kernel BSS/IE parsing and GET_SCAN request; no physical hardware run. |
| `clients/packagekit/installer` | installer.cpp, installer.h | Peer-tested client surface | clients/packagekit/installer.rs. See clients/packagekit/PORT.md: all 19 original cases plus legacy Package and two owner-replacement regressions on a synthetic private D-Bus peer. No actual installation or package backend. |
| `clients/packagekit/transaction` | transaction.cpp, transaction.h | Peer-tested client surface | clients/packagekit/transaction.rs. See clients/packagekit/PORT.md: all 19 original cases plus legacy Package and two owner-replacement regressions on a synthetic private D-Bus peer. No actual installation or package backend. |
| `clients/packagekit/updates` | updates.cpp, updates.h | Peer-tested client surface | clients/packagekit/updates.rs. See clients/packagekit/PORT.md: all 19 original cases plus legacy Package and two owner-replacement regressions on a synthetic private D-Bus peer. No actual installation or package backend. |
| `clients/powerprofiles/power_profiles` | power_profiles.cpp, power_profiles.h | Verified on D-Bus peer | clients/powerprofiles/mod.rs; 4 original scenarios passed with injected service, independent wire constants and a post-echo marker. No real machine power profile was read or modified. |
| `clients/timedate/time_date` | time_date.cpp, time_date.h | Verified on D-Bus peer | clients/timedate/mod.rs; both original scenarios passed; also checks Toolkit logging on rejected writes and callback lifetime on a missing bus; no real clock changes, daemon/polkit not exercised. |
| `clients/upower/battery_status` | battery_status.cpp, battery_status.h | Peer-tested client surface | clients/upower/battery_status.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `clients/upower/device` | device.cpp, device.h | Peer-tested client surface | clients/upower/device.rs. See clients/PORTING.md for grouping, ownership and C++/Rust API differences; native services, brokers and hardware are not implied. |
| `common/framework_i18n` | framework_i18n.h | Verified | common/framework_i18n.rs delegates to the pinned Toolkit. tests/domain.rs checks binding, no application-domain switch, named plural fallback and contextual fallback. GNU msgfmt compiled all 23 original catalogs. tests/russian.rs compiled and used the original translated PO in an isolated GNU locale process. |
| `files/applications_folder` | applications_folder.cpp | Not verified | No verified Rust equivalent recorded. |
| `files/applications_folder_p` | applications_folder_p.h | Not verified | No verified Rust equivalent recorded. |
| `files/async_p` | async_p.cpp, async_p.h | Not verified | No verified Rust equivalent recorded. |
| `files/background_release` | background_release.h | Not verified | No verified Rust equivalent recorded. |
| `files/directory_lister` | directory_lister.cpp, directory_lister.h | Not verified | No verified Rust equivalent recorded. |
| `files/directory_model` | directory_model.cpp, directory_model.h | Not verified | No verified Rust equivalent recorded. |
| `files/error` | error.cpp, error.h | Not verified | No verified Rust equivalent recorded. |
| `files/file_enumerator` | file_enumerator.cpp, file_enumerator.h | Not verified | No verified Rust equivalent recorded. |
| `files/file_item` | file_item.cpp, file_item.h | Not verified | No verified Rust equivalent recorded. |
| `files/file_path` | file_path.cpp, file_path.h | Not verified | No verified Rust equivalent recorded. |
| `files/file_system_url` | file_system_url.cpp, file_system_url.h | Not verified | No verified Rust equivalent recorded. |
| `files/file_watcher` | file_watcher.cpp, file_watcher.h | Not verified | No verified Rust equivalent recorded. |
| `files/local_file_system` | local_file_system.cpp, local_file_system.h | Not verified | No verified Rust equivalent recorded. |
| `files/mime_sniffer` | mime_sniffer.cpp | Not verified | No verified Rust equivalent recorded. |
| `files/mime_sniffer_p` | mime_sniffer_p.h | Not verified | No verified Rust equivalent recorded. |
| `files/mime_types` | mime_types.cpp, mime_types.h | Not verified | No verified Rust equivalent recorded. |
| `files/operation_context` | operation_context.cpp, operation_context.h | Not verified | No verified Rust equivalent recorded. |
| `files/path_utils_p` | path_utils_p.h | Not verified | No verified Rust equivalent recorded. |
| `files/posix_p` | posix_p.h | Not verified | No verified Rust equivalent recorded. |
| `files/task` | task.cpp, task.h | Not verified | No verified Rust equivalent recorded. |
| `files/thumbnails/md5_p` | md5_p.cpp, md5_p.h | Not verified | No verified Rust equivalent recorded. |
| `files/thumbnails/thumbnail_cache` | thumbnail_cache.cpp, thumbnail_cache.h | Not verified | No verified Rust equivalent recorded. |
| `files/thumbnails/thumbnailers` | thumbnailers.cpp | Not verified | No verified Rust equivalent recorded. |
| `files/thumbnails/thumbnailers_p` | thumbnailers_p.h | Not verified | No verified Rust equivalent recorded. |
| `files/trash` | trash.cpp | Not verified | No verified Rust equivalent recorded. |
| `files/trash_directory` | trash_directory.cpp | Not verified | No verified Rust equivalent recorded. |
| `files/trash_directory_p` | trash_directory_p.h | Not verified | No verified Rust equivalent recorded. |
| `files/trash_monitor` | trash_monitor.cpp, trash_monitor.h | Not verified | No verified Rust equivalent recorded. |
| `files/url` | url.cpp, url.h | Not verified | No verified Rust equivalent recorded. |
| `files/volume_manager` | volume_manager.cpp, volume_manager.h | Not verified | No verified Rust equivalent recorded. |
| `pdf/document` | document.cpp, document.h | Not verified | No verified Rust equivalent recorded. |
| `pdf/system_fonts` | system_fonts.cpp | Not verified | No verified Rust equivalent recorded. |
| `pdf/system_fonts_p` | system_fonts_p.h | Not verified | No verified Rust equivalent recorded. |
| `pdf/thumbnailer` | thumbnailer.cpp | Not verified | No verified Rust equivalent recorded. |

## Original tests

23 source test files, 275 named cases.

**Evidence classes** (mutually exclusive per original case): **direct** = the corresponding main behavior asserted at its stated boundary (may be paired D-Bus, not a broker); **grouped** = a larger Rust fixture exercises the scenario, not an assertion-for-assertion port; **partial** = a model, subset, or simulated event instead of the full scenario; **blocked** = no matching full scenario could run because of an identified external constraint; **unported** = no mapped passing test evidence. Counts are original case rows, not Rust functions or claims about hardware.

| Area | Direct | Grouped | Partial | Blocked | Unported | Total |
|---|---:|---:|---:|---:|---:|---:|
| clients | 71 | 91 | 10 | 1 | 0 | 173 |
| files | 0 | 0 | 0 | 0 | 91 | 91 |
| pdf | 0 | 0 | 0 | 0 | 11 | 11 |
| All | 71 | 91 | 10 | 1 | 102 | 275 |

### `clients/accounts/tests/account_picture_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `AccountPictureTest.ListsThePresetFilesSorted` | grouped | Grouped fixture coverage | clients/accounts/account_picture.rs::presets. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountPictureTest.PicksOneOfThePresets` | grouped | Grouped fixture coverage | clients/accounts/account_picture.rs::presets. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountPictureTest.NoPresetsPickNothing` | grouped | Grouped fixture coverage | clients/accounts/account_picture.rs::presets. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountPictureColor.IsTheSameForOneUserName` | grouped | Grouped fixture coverage | clients/accounts/account_picture.rs::presets. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |

### `clients/accounts/tests/accounts_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `AccountsTest.ListsAccountsAndReadsTheirValues` | grouped | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountsTest.ASetValueShowsUntilTheServiceAnswers` | grouped | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountsTest.ARefusedValueGoesBack` | grouped | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountsTest.CreatesAndDeletesAccounts` | grouped | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountsTest.AFailedCreationReportsTheServicesMessage` | grouped | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |

### `clients/audio/tests/audio_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `AudioTest.VolumeScale` | direct | Numerical fixture tested | scale_and_balance: nonlinear conversion, NaN, clamping, relative levels, raising silent channels. See clients/audio/README.md. |
| `AudioTest.ParseProperties` | direct | SPA/model fixture tested | parse_properties_from_real_spa_pod_bytes, spa_per_channel_precedes_scalar_in_both_orders: tagged SPA Props, exact stereo channel map, scalar precedence, nonfinite values, names and absent card. See clients/audio/README.md. |
| `AudioTest.ParseProfilesAndRoutes` | direct | SPA/model fixture tested | profile_choice_is_deduplicated_and_availability_preserved and card_routes_are_filtered_and_profile_change_invalidates_active_route: profile selection, direction/device/profile filtering, active route invalidation. See clients/audio/README.md. |
| `AudioTest.DiscoveryAndModels` | partial | Partial fixture coverage; native scenario not verified | discovery_and_models_filter_by_class_and_sort_initial_rows, filters_internal_and_dummy. Native discovery of a virtual sink is included in the private-daemon fixture. See clients/audio/README.md. |
| `AudioTest.VolumeAndMute` | partial | Partial fixture coverage; native scenario not verified | scale_and_balance, plus private-daemon setting/reading back volume, mute, stereo channels, relative balance, and rejecting invalid channel requests. No physical or input-device writes were tested. See clients/audio/README.md. |
| `AudioTest.ExternalChanges` | partial | Partial fixture coverage; native scenario not verified | Toolkit model data notification unit fixture; private daemon uses a second independent client to change volume/mute and waits for the first to observe them. See clients/audio/README.md. |
| `AudioTest.DefaultDevices` | partial | Partial fixture coverage; native scenario not verified | Model and registry tests follow actual default node names and removal. Native metadata writes select configured sink/source; WirePlumber policy promotion into the current default is not daemon-tested here. See clients/audio/README.md. |
| `AudioTest.Hotplug` | partial | Partial fixture coverage; native scenario not verified | hotplug_defaults_external_data_and_reused_id_notify verifies row lifecycle, order, serial reuse, changes. Private-daemon fixture creates and drops an ephemeral adapter; replacement default chosen by a policy manager is not exercised. See clients/audio/README.md. |
| `AudioTest.HardwareRoutes` | partial | Partial fixture coverage; native scenario not verified | Native Device listeners/writes and saved route/profile PODs implemented; synthetic card/route fixtures exercise selection/invalidation, no actual or exported mock hardware-card transaction run. See clients/audio/README.md. |
| `AudioTest.StreamRouting` | partial | Partial fixture coverage; native scenario not verified | defaults_and_streams_are_directional checks matching playback/sink and link removal. Native set-target metadata and bulk switching implemented; actual WirePlumber relink, stream mute/level, and capture routing not validated end to end. See clients/audio/README.md. |
| `AudioTest.Monitor` | partial | Partial fixture coverage; native scenario not verified | peak_meter_decay_and_invalid_numbers runs supplied numerical samples. Native target-serial stream, sink/mic policy, bounds-checked Float32 reads implemented. No live capture, playback or generated test tone used. See clients/audio/README.md. |
| `AudioTest.Reconnect` | blocked | Native daemon scenario not verified | Session clears its backend/snapshot on disconnection and spaces retries one second apart. An actual stop/restart with a live monitor has not been run in the socket-restricted environment. See clients/audio/README.md. |
| `AudioTest.LastBackendComesAndGoes` | partial | Partial fixture coverage; native scenario not verified | last_shared_session_releases_and_comes_back_without_connecting verifies weak reuse and drop over five cycles. Private daemon also opens, enumerates and drops a fresh native backend five times; no leak measurement. See clients/audio/README.md. |

### `clients/bluez/tests/manager_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `ManagerTest.AvailabilityDoesNotDependOnPower` | grouped | Grouped peer scenario | clients/bluez/tests.rs::availability_power_restart; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.PropertiesAndHotplug` | grouped | Grouped peer scenario | clients/bluez/tests.rs::properties_and_hotplug; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.RemovedChildObjectIsDropped` | grouped | Grouped peer scenario | clients/bluez/tests.rs::device_information_and_removed_child; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ModelKeepsOrder` | grouped | Grouped peer scenario | clients/bluez/tests.rs::model_filters_order_multiple_adapters; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ModelFilters` | grouped | Grouped peer scenario | clients/bluez/tests.rs::model_filters_order_multiple_adapters; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.DiscoveryOwnership` | grouped | Grouped peer scenario | clients/bluez/tests.rs::discovery_ownership_retry; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.PairTrustConnectForget` | grouped | Grouped peer scenario | clients/bluez/tests.rs::pair_default_trust_connect_forget; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.DeviceInformation` | grouped | Grouped peer scenario | clients/bluez/tests.rs::device_information_and_removed_child; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.PairThroughDefaultAgent` | grouped | Grouped peer scenario | clients/bluez/tests.rs::pair_default_trust_connect_forget; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.DisplayedCodeClosesWhenPaired` | grouped | Grouped peer scenario | clients/bluez/tests.rs::prompt_confirmation_validation_concurrent_cancel; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.FailedPairDoesNotTrust` | grouped | Grouped peer scenario | clients/bluez/tests.rs::failed_pair_does_not_trust; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ConnectFailureIsExplained` | grouped | Grouped peer scenario | clients/bluez/tests.rs::connect_failure_explained; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.DismissedPairingIsQuiet` | grouped | Grouped peer scenario | clients/bluez/tests.rs::dismissed_pairing_is_quiet; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ConfirmationAndValidation` | grouped | Grouped peer scenario | clients/bluez/tests.rs::prompt_confirmation_validation_concurrent_cancel, pincode_validation_and_rejected_authorization; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.CancellationAndConcurrentRequests` | grouped | Grouped peer scenario | clients/bluez/tests.rs::prompt_confirmation_validation_concurrent_cancel, pincode_validation_and_rejected_authorization; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.RestartAndPendingOperation` | grouped | Grouped peer scenario | clients/bluez/tests.rs::restart_ignores_old_pair_completion; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ClosingPageCancelsPendingPair` | grouped | Grouped peer scenario | clients/bluez/tests.rs::closing_page_cancels_pending_pair; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.RejectForeignAgentCaller` | grouped | Grouped peer scenario | clients/bluez/tests.rs::agent_rejects_foreign_sender; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.SnapshotPreservesConcurrentEvents` | grouped | Grouped peer scenario | clients/bluez/tests.rs::snapshot_preserves_concurrent_events; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.InvalidatedPropertiesDoNotOverwriteNewSignals` | grouped | Grouped peer scenario | clients/bluez/tests.rs::invalidated_properties_do_not_overwrite_new_signals; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.RefreshOfRemovedObjectIsNotAnError` | grouped | Grouped peer scenario | clients/bluez/tests.rs::removed_object_refresh_is_quiet; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.FailedDiscoveryCanBeRetried` | grouped | Grouped peer scenario | clients/bluez/tests.rs::discovery_ownership_retry; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.MultipleAdapters` | grouped | Grouped peer scenario | clients/bluez/tests.rs::model_filters_order_multiple_adapters; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |

### `clients/display/tests/display_client_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `DisplayClientTest.RequestsNeedTheService` | direct | Peer fixture tested | clients/display/tests.rs::private_bus_missing_service_never_returns_success; see clients/display/README.md for API-level differences. |
| `DisplayClientTest.SendsTheNightLight` | direct | Peer fixture tested | clients/display/tests.rs::sends_the_night_light (exact NoReplyExpected flag); see clients/display/README.md for API-level differences. |
| `DisplayClientTest.CompletesWhenTheOperationFinishesAfterTheReply` | direct | Peer fixture tested | clients/display/tests.rs::later_verdict_is_not_the_acceptance_reply; see clients/display/README.md for API-level differences. |
| `DisplayClientTest.CompletesWhenARejectionArrivesBeforeTheReply` | direct | Peer fixture tested | clients/display/tests.rs::private_bus_early_operation_and_unrelated_result; see clients/display/README.md for API-level differences. |
| `DisplayClientTest.EachRequestGetsItsOwnResult` | direct | Peer fixture tested | clients/display/tests.rs::each_concurrent_request_gets_its_own_result; see clients/display/README.md for API-level differences. |
| `DisplayClientTest.LosingTheServiceFailsWhatIsPending` | direct | Peer fixture tested | clients/display/tests.rs::losing_service_fails_pending_request; see clients/display/README.md for API-level differences. |

### `clients/display/tests/output_model_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `OutputModelTest.StateRefreshKeepsRowsAndLayout` | direct | Model fixture tested | clients/display/output_tests.rs::state_refresh_keeps_rows_and_layout; see clients/display/README.md for API-level differences. |
| `OutputModelTest.OnlyModeChangesNeedConfirmation` | direct | Model fixture tested | clients/display/output_tests.rs::only_mode_changes_need_confirmation; see clients/display/README.md for API-level differences. |
| `OutputModelTest.MirroringThePrimaryHandsItToTheSource` | direct | Model fixture tested | clients/display/output_tests.rs::mirroring_the_primary_hands_it_to_the_source; see clients/display/README.md for API-level differences. |
| `OutputModelTest.MirroringThePrimaryNeedsAnExtendedSource` | direct | Model fixture tested | clients/display/output_tests.rs::mirroring_primary_needs_an_extended_source; see clients/display/README.md for API-level differences. |
| `OutputModelTest.SwitchingOffAMirrorSourceKeepsItsMirrorsOn` | direct | Model fixture tested | clients/display/output_tests.rs::switching_off_mirror_source_keeps_mirrors_on; see clients/display/README.md for API-level differences. |
| `OutputModelTest.MirroringAMirrorSourceMovesItsMirrors` | direct | Model fixture tested | clients/display/output_tests.rs::mirroring_mirror_source_moves_its_mirrors; see clients/display/README.md for API-level differences. |
| `OutputModelTest.SelectedResolutionAndRefreshStayConsistent` | direct | Model fixture tested | clients/display/output_tests.rs::selected_resolution_and_refresh_stay_consistent; see clients/display/README.md for API-level differences. |
| `OutputModelTest.ExternalStateDoesNotBecomeAnEdit` | direct | Model fixture tested | clients/display/output_tests.rs::external_state_does_not_become_an_edit; see clients/display/README.md for API-level differences. |
| `OutputModelTest.RecommendationsFollowTheCompositor` | direct | Model fixture tested | clients/display/output_tests.rs::recommendations_follow_the_compositor; see clients/display/README.md for API-level differences. |
| `OutputModelTest.ScreensAreNamedForPeople` | direct | Model fixture tested | clients/display/output_tests.rs::screens_are_named_for_people; see clients/display/README.md for API-level differences. |
| `OutputModelTest.RotationsMapBothWays` | direct | Model fixture tested | clients/display/output_tests.rs::rotations_map_both_ways; see clients/display/README.md for API-level differences. |

### `clients/fprint/tests/fprint_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `FprintTest.ReadsTheReaderAndTheStoredFingers` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::reader_list_remove_errors_and_empty. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.NoReaderMeansNotAvailable` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::no_device_or_service. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.NoReaderWithoutTheService` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::no_device_or_service. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.NoStoredFingersIsNotAnError` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::reader_list_remove_errors_and_empty. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.DeletingClaimsTheReaderAndGivesItBack` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::reader_list_remove_errors_and_empty. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.DeletingWhileTheReaderIsBusyFails` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::reader_list_remove_errors_and_empty. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.EnrollmentFollowsTheScans` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_progress_and_release. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.EnrollmentRefusedByPolkitGivesTheReaderBack` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.EnrollmentOnABusyReaderFails` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.EnrollmentReportsWhyItFailed` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.CancellingStopsTheEnrollmentAndGivesTheReaderBack` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.DroppingAnEnrollmentGivesTheReaderBack` | grouped | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |

### `clients/networkmanager/tests/client_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `ClientTest.ListsNetworksByName` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_network_rows_hidden_and_changing_access_points_on_wire; see PORT.md. |
| `ClientTest.HiddenAccessPointJoinsOnceNamed` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_network_rows_hidden_and_changing_access_points_on_wire; see PORT.md. |
| `ClientTest.RowStaysWhileItsAccessPointsChange` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_network_rows_hidden_and_changing_access_points_on_wire; see PORT.md. |
| `ClientTest.AgedOutNetworkStaysUntilScansMissIt` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_aged_hotspot_and_private_profile_wire_lifecycle; see PORT.md. |
| `ClientTest.RememberedNetworkIsJoinedOnceScanned` | direct | Private wire test | clients/networkmanager/lifecycle_tests.rs::remembered_join_waits_for_new_ap_after_scan; see clients/networkmanager/PORT.md. |
| `ClientTest.UnreadableProfileStillShowsItsNetworkInUse` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_aged_hotspot_and_private_profile_wire_lifecycle; see PORT.md. |
| `ClientTest.JoiningSendsATypedPartialProfile` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_typed_personal_enterprise_and_hidden_joins_on_wire; see PORT.md. |
| `ClientTest.FailedJoinIsForgotten` | direct | Private wire test | clients/networkmanager/lifecycle_tests.rs::absent_hotspot_and_failed_join_are_reported; see clients/networkmanager/PORT.md. |
| `ClientTest.EnterpriseJoinSendsOnlyTheSignIn` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_typed_personal_enterprise_and_hidden_joins_on_wire; see PORT.md. |
| `ClientTest.HiddenNetworkIsSpeltOut` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_typed_personal_enterprise_and_hidden_joins_on_wire; see PORT.md. |
| `ClientTest.UpdateKeepsWhatItDoesNotChange` | direct | Private wire test | clients/networkmanager/tests.rs::private_bus_reads_scans_updates_and_switches; see clients/networkmanager/PORT.md. |
| `ClientTest.IpSettingsAreSavedAndReapplied` | direct | Private wire test | clients/networkmanager/lifecycle_tests.rs::saved_ip_is_reapplied_once_and_unchanged_form_is_not_rewritten; see clients/networkmanager/PORT.md. |
| `ClientTest.ScansOnlyDevicesThatCan` | direct | Private wire test | clients/networkmanager/tests.rs::private_bus_reads_scans_updates_and_switches; see clients/networkmanager/PORT.md. |
| `ClientTest.SwitchesGoToNetworkManager` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_switches_change_wireless_and_disconnect_only_ethernet; see PORT.md. |
| `ClientTest.DisconnectingAWiredProfileLeavesEthernetOn` | direct | Private wire test | clients/networkmanager/lifecycle_tests.rs::wired_disconnect_does_not_disable_the_device; see clients/networkmanager/PORT.md. |
| `ClientTest.HotspotKeepsOneProfile` | direct | Private wire test | clients/networkmanager/lifecycle_tests.rs::hotspot_reuses_uuid_and_names_replaced_network; see clients/networkmanager/PORT.md. |
| `ClientTest.HotspotThatNeverComesUpIsReported` | direct | Private wire test | clients/networkmanager/lifecycle_tests.rs::pending_hotspot_failure_is_delivered_from_state_signal; see clients/networkmanager/PORT.md. |
| `ClientTest.HotspotGoneBeforeReplyIsReported` | direct | Private wire test | clients/networkmanager/lifecycle_tests.rs::absent_hotspot_and_failed_join_are_reported; see clients/networkmanager/PORT.md. |
| `ClientTest.HotspotNamesTheNetworkItWouldEnd` | direct | Private wire test | clients/networkmanager/lifecycle_tests.rs::hotspot_reuses_uuid_and_names_replaced_network; see clients/networkmanager/PORT.md. |
| `ClientTest.VpnRowsFollowTheirState` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_vpn_rows_and_failure_notifications_follow_wire_signals; see PORT.md. |
| `ClientTest.RejectedActivationShowsTheMissingVpnPluginWithoutAProfileChange` | direct | Private wire + model test | clients/networkmanager/tests.rs::rejected_vpn_activation_refreshes_without_a_profile_mutation; see clients/networkmanager/PORT.md. |
| `ClientTest.VpnFailureIsReported` | direct | Original stateful wire scenario | clients/networkmanager/original_wire_tests.rs::original_vpn_rows_and_failure_notifications_follow_wire_signals; see PORT.md. |
| `ClientTest.VpnFormIsSavedInTheProfile` | direct | Private wire test | clients/networkmanager/lifecycle_tests.rs::vpn_form_is_saved_once_and_invalid_form_never_overwrites; see clients/networkmanager/PORT.md. |
| `ClientTest.WireGuardReadsBackFromDBus` | direct | Profile/form wire regression | clients/networkmanager/lifecycle_tests.rs::manual_vpn_and_wireguard_import_are_private_non_autoconnect; see clients/networkmanager/PORT.md. |
| `ClientTest.VpnAddedByHandIsPrivate` | direct | Profile/form wire regression | clients/networkmanager/lifecycle_tests.rs::manual_vpn_and_wireguard_import_are_private_non_autoconnect; see clients/networkmanager/PORT.md. |
| `ClientTest.WireGuardImportsAsPrivateAndManual` | direct | Profile/form wire regression | clients/networkmanager/lifecycle_tests.rs::manual_vpn_and_wireguard_import_are_private_non_autoconnect; see clients/networkmanager/PORT.md. |
| `ClientTest.ReloadsAfterRestart` | partial | Broker-only unique-owner replacement not run; peer wire lifecycle tested | clients/networkmanager/original_wire_tests.rs::original_five_rows_disappear_and_reload_once_on_restart; see PORT.md. |

### `clients/networkmanager/tests/ip_utils_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `IpUtils.ReadsAnAutomaticProfile` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::automatic_and_unknown_methods; see clients/networkmanager/PORT.md. |
| `IpUtils.ReadsAManualProfile` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::manual_changes_keep_other_addresses; see clients/networkmanager/PORT.md. |
| `IpUtils.PrefersDnsData` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::dns_format_preserves_server_name_when_supported; see clients/networkmanager/PORT.md. |
| `IpUtils.ChecksTheForm` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::manual_validation; see clients/networkmanager/PORT.md. |
| `IpUtils.ChecksIpv6` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::manual_validation; see clients/networkmanager/PORT.md. |
| `IpUtils.WritesAManualSetup` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::manual_changes_keep_other_addresses; see clients/networkmanager/PORT.md. |
| `IpUtils.KeepsFurtherAddresses` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::manual_changes_keep_other_addresses; see clients/networkmanager/PORT.md. |
| `IpUtils.WritesNameServers` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::dns_format_preserves_server_name_when_supported; see clients/networkmanager/PORT.md. |
| `IpUtils.AutomaticDnsOfAnIpv6OnlyProfile` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::ipv6_only_dns_and_turn_off; see clients/networkmanager/PORT.md. |
| `IpUtils.WritesDnsDataWhereItCameFrom` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::dns_format_preserves_server_name_when_supported; see clients/networkmanager/PORT.md. |
| `IpUtils.TurnsAFamilyOff` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::ipv6_only_dns_and_turn_off; see clients/networkmanager/PORT.md. |
| `IpUtils.RefusesAnIncompleteForm` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/ip.rs::manual_validation; see clients/networkmanager/PORT.md. |

### `clients/networkmanager/tests/secret_reader_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `SecretReaderTest.DismissedPromptAnswersWithNothing` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/secret_reader.rs::dismissed_prompt_returns_nothing_and_closes_session; see clients/networkmanager/PORT.md. |

### `clients/networkmanager/tests/vpn_schema_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `VpnSchema.EveryKindHasAServerField` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/schema.rs::every_kind_has_a_server_field; see clients/networkmanager/PORT.md. |
| `VpnSchema.RequiredFieldsAreChecked` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/schema.rs::required_fields_are_checked; see clients/networkmanager/PORT.md. |
| `VpnSchema.OpenVpnRoundTrip` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/schema.rs::openvpn_round_trip; see clients/networkmanager/PORT.md. |
| `VpnSchema.KeysTheFormDoesNotKnowStay` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/schema.rs::unknown_and_hidden_keys_survive; see clients/networkmanager/PORT.md. |
| `VpnSchema.PppOptionsAreInvertedAndExclusive` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/schema.rs::ppp_options_inverted_and_exclusive; see clients/networkmanager/PORT.md. |
| `VpnSchema.SstpDefaultsAreYes` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/schema.rs::sstp_defaults; see clients/networkmanager/PORT.md. |
| `VpnSchema.LegacyTypeKeysFollowTheFlags` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/schema.rs::legacy_type_keys; see clients/networkmanager/PORT.md. |
| `VpnSchema.FortiOtpFlagsAreNumbers` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/schema.rs::forti_otp_flags; see clients/networkmanager/PORT.md. |
| `VpnSchema.ConditionsAcceptTheEmptyValue` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/schema.rs::conditions_accept_empty; see clients/networkmanager/PORT.md. |

### `clients/networkmanager/tests/vpn_utils_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `VpnUtilsTest.ReadsInstalledPlugins` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/vpn.rs::plugin_names_and_manual_kinds; see clients/networkmanager/PORT.md. |
| `VpnUtilsTest.UserNames` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/vpn.rs::user_names; see clients/networkmanager/PORT.md. |
| `VpnUtilsTest.KindsByHand` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/vpn.rs::plugin_names_and_manual_kinds; see clients/networkmanager/PORT.md. |
| `VpnUtilsTest.WireGuardByHand` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wireguard.rs::edit_and_keep_search; see clients/networkmanager/PORT.md. |
| `VpnUtilsTest.WireGuardSearchDomainsSurviveSaves` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wireguard.rs::edit_and_keep_search; see clients/networkmanager/PORT.md. |
| `VpnUtilsTest.Failures` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/vpn.rs::failure_reasons; see clients/networkmanager/PORT.md. |
| `VpnUtilsTest.ReadsWireGuard` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wireguard.rs::read_and_export; see clients/networkmanager/PORT.md. |
| `VpnUtilsTest.RejectsWhatIsNotWireGuard` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wireguard.rs::invalid_input; see clients/networkmanager/PORT.md. |

### `clients/networkmanager/tests/wifi_utils_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `WifiUtils.SsidLabels` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wifi.rs::ssids; see clients/networkmanager/PORT.md. |
| `WifiUtils.HiddenSsids` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wifi.rs::ssids; see clients/networkmanager/PORT.md. |
| `WifiUtils.Security` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wifi.rs::security_flags; see clients/networkmanager/PORT.md. |
| `WifiUtils.Secrets` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wifi.rs::secrets; see clients/networkmanager/PORT.md. |
| `WifiUtils.Strength` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wifi.rs::strength; see clients/networkmanager/PORT.md. |
| `WifiUtils.SsidBytesCutOnACharacter` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wifi.rs::ssids; see clients/networkmanager/PORT.md. |
| `WifiUtils.StandardFromInformationElements` | grouped | Grouped source-specific fixture; not assertion-for-assertion | clients/networkmanager/wifi.rs::standards; see clients/networkmanager/PORT.md. |

### `clients/packagekit/tests/updates_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `UpdatesTest.LoadsWithoutFetchingTheLists` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::loads_without_fetching_lists. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.ChecksAfterFetchingTheLists` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::checks_after_fetching_lists. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AFailedRefreshIsAnError` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::failed_refresh_is_error. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.InstallsDownloadingThenInstalling` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::installs_downloading_then_installing. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.ADismissedPasswordPromptLeavesTheUpdatesAvailable` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::dismissed_prompt_preserves_updates. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AStoppedUpdateIsAvailableAgain` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::stopped_update_available_again. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.FollowsAnUpdateAlreadyRunning` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::follows_active_update. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AnUpdateGoneBeforeItIsFollowedIsNoInstall` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::vanished_update_not_installed. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AFailedBackgroundCheckChangesNothing` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::failed_background_check_changes_nothing. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.ACheckTakesOverFromABackgroundOne` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::check_takes_over_background. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.InstallsAPackageTheListsKnow` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::installs_known_package. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.InstallsOnlyThePackageOfThisArchitecture` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::native_arch_only. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.AnInstalledPackageIsInstalledAtOnce` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::already_installed. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.FetchesTheListsOnceForAnUnknownName` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::fetches_once_for_unknown_name. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.ANameNoSourceHasIsUnavailable` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::unavailable_then_retried. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.AFailedFetchIsAnError` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::failed_package_fetch_is_error. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.ADismissedPasswordPromptOrAStopIsIdleAgain` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::dismissed_or_stopped_install_returns_idle. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.NothingStopsItWhileThePasswordIsAskedFor` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::cannot_cancel_password_prompt. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AvailabilityFollowsTheDaemon` | direct | Verified on D-Bus peer | clients/tests/packagekit.rs::availability_follows_daemon. Original regression on a private paired D-Bus transport; real broker not run. |

### `clients/powerprofiles/tests/power_profiles_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `PowerProfilesTest.ReadsTheProfiles` | direct | Verified on D-Bus peer | clients/tests/time_power.rs::reads_the_profiles; fake service, typed messages. Default private-daemon path not executed on this host. |
| `PowerProfilesTest.AChosenProfileShowsAtOnce` | direct | Verified on D-Bus peer | clients/tests/time_power.rs::a_chosen_profile_shows_at_once; fake service, typed messages. Default private-daemon path not executed on this host. |
| `PowerProfilesTest.ARefusedProfileGoesBack` | direct | Verified on D-Bus peer | clients/tests/time_power.rs::a_refused_profile_goes_back; fake service, typed messages. Default private-daemon path not executed on this host. |
| `PowerProfilesTest.FollowsTheDaemon` | direct | Verified on D-Bus peer | clients/tests/time_power.rs::follows_the_daemon; fake service, typed messages. Default private-daemon path not executed on this host. |

### `clients/timedate/tests/time_date_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `TimeDateTest.ReadsAtOnceAndFollowsChanges` | direct | Verified on D-Bus peer | clients/tests/time_power.rs::reads_at_once_and_follows_changes; fake service, typed messages. Default private-daemon path not executed on this host. |
| `TimeDateTest.SetsTheTimezone` | direct | Verified on D-Bus peer | clients/tests/time_power.rs::sets_the_timezone; fake service, typed messages. Default private-daemon path not executed on this host. |

### `clients/upower/tests/upower_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `UPowerTest.ReadyWithoutABattery` | grouped | Grouped fixture coverage | clients/tests/upower.rs::login_and_absent_and_shared. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.BatteryStatusReadsAndFollowsTheService` | grouped | Grouped fixture coverage | clients/tests/upower.rs::powered_session_follows_services. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.ThePowerSourceFollowsUPower` | grouped | Grouped fixture coverage | clients/tests/upower.rs::powered_session_follows_services. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.WithoutASessionBusTheDisplayDeviceIsRead` | grouped | Grouped fixture coverage | clients/tests/upower.rs::login_and_absent_and_shared. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.WithoutASessionBusOrABatteryNothingIsAvailable` | grouped | Grouped fixture coverage | clients/tests/upower.rs::login_and_absent_and_shared. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.SharedStatusIsOneWhileHeld` | grouped | Grouped fixture coverage | clients/tests/upower.rs::login_and_absent_and_shared. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.DeviceReadsItsChargeLimit` | grouped | Grouped fixture coverage | clients/tests/upower.rs::device_threshold_and_history. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.EnablingTheChargeLimitMayAskAndAnnouncesIt` | grouped | Grouped fixture coverage | clients/tests/upower.rs::device_threshold_and_history. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.HistoryComesBackAsSamples` | grouped | Grouped fixture coverage | clients/tests/upower.rs::device_threshold_and_history. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.HistoryOfAMissingDeviceIsEmpty` | grouped | Grouped fixture coverage | clients/tests/upower.rs::device_threshold_and_history. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |

### `files/tests/copy_conflict_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `CopyConflictTest.SkippingAnExistingFileTransfersNoBytes` | unported | Not verified | Not run as a corresponding Rust regression. |
| `CopyConflictTest.AFileAppearingDuringCopyStillRequiresConfirmation` | unported | Not verified | Not run as a corresponding Rust regression. |
| `CopyConflictTest.MtpUsesTheFinalNameFromTheFirstWrite` | unported | Not verified | Not run as a corresponding Rust regression. |
| `CopyConflictTest.CancelingAnMtpCopyRemovesOnlyTheNewFile` | unported | Not verified | Not run as a corresponding Rust regression. |

### `files/tests/files_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `FilesTest.PathsAndUrls` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.EnumerationAndMetadata` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CopyRecursiveSymlinksAndPermissions` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.Conflicts` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.DirectoryConflictPreservesDestination` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ApplicationBundleConflictReplacesItWhole` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ASharedFolderGetsGroupWritableItems` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SelfAndDescendantProtection` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ReplacingAFolderThatHoldsTheSourceIsRefused` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.DestinationSymlinkIsNotFollowed` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CancellationCleansStaging` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CancelBeforeMutation` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SizeDoesNotFollowSymlinks` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SparseLargeFile` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.DataAroundHolesCopiesExactly` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SpecialFilesRejected` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.RemoveStopsAtMounts` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.RenameToANewCaseWhereNamesIgnoreCase` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.MovingAHardLinkOntoItsTwinIsRefused` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.PermissionErrors` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashRestoreAndConflicts` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashRecursiveDuplicateAndEmpty` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashForgetsCachedDirectorySizes` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.LongTrashNameAndOrphanMetadata` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.RestoreRecreatesFolder` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.MalformedTrashInfo` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashInfoThatIsNoFile` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.VolumeTrashListsRestoresAndEmpties` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.VolumeTrashKeepsItemsOnVolume` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashMonitorSeesVolumes` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashWatchesOnlyVolumesThatCanHoldOne` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashMonitorBacksOffFailingWatch` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashOnAnotherFilesystem` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashListingFollowsVolumes` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.WatcherAndStableModel` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SearchFindsNamesAtAnyDepth` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SearchStopsWhenAFolderOpens` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.RefreshDetectsChangedContents` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SniffsTypesByNameAndContents` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ListingDetectsEveryType` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ListedNamesMatchTheirUrls` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.LargeListingHasEveryFileOnce` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ModelFollowsChangesBetweenUnchangedRows` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ModelKeepsRowsForCollidingNames` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.WatcherIgnoresUnrelatedSiblings` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.WatcherFollowsRecreatedDirectory` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.WatcherDirectoryRemoval` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.MissingDirectoryReportsOnce` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.StaleListingAndDestruction` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.AsynchronousTasksAndPaste` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ConflictResolutionAppliesToAll` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.DuplicateConflictAnswerIsRefused` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.PasteIntoOwnFolderDuplicatesWithoutAsking` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.AsynchronousConflictAndCancel` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.AdministratorFolderAsksBeforeTheHelper` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerTrashUndo` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerTrashRedo` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerCopyUndo` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerMergeHasNoUndo` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerMoveUndo` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerRenameAndMkdirUndo` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerFailedUndoIsDropped` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerEmptyTrashForgetsRestores` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CrossDeviceMove` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ProgressIncludesTotalsAndCurrentPath` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CopyThatCannotFitFailsBeforeWriting` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.PreparationSharesCancellation` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TaskDestructionWhileWaiting` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.AsynchronousErrorsAndMkdir` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.LinkDrop` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.LinkDoesNotReplaceWhatItPointsTo` | unported | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TypeDescriptionsAndIcons` | unported | Not verified | Not run as a corresponding Rust regression. |

### `files/tests/mime_sniffer_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `MimeSnifferTest.LocalDirectoryDeletesSystemGlobs` | unported | Not verified | Not run as a corresponding Rust regression. |

### `files/tests/thumbnailers_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `ThumbnailersTest.RunsInstalledThumbnailer` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.ApplicationBundlesGoToTheirThumbnailer` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.ImagesStayInProcess` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.MediaGoStraightToTheThumbnailer` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.FontsGetAPageWithTheirLetters` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.CachedThumbnailsAreReadWithoutGenerating` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.TruncatedCacheEntryIsNotServed` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.FailureIsRemembered` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.HangingThumbnailerIsStopped` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.SkipsMissingPrograms` | unported | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.PicksUpNewThumbnailers` | unported | Not verified | Not run as a corresponding Rust regression. |

### `files/tests/volume_manager_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `VolumeManagerTest.LifecycleAndOperations` | unported | Not verified | Not run as a corresponding Rust regression. |
| `VolumeManagerTest.EncryptedVolumeUnlocksMountsAndLocks` | unported | Not verified | Not run as a corresponding Rust regression. |
| `VolumeManagerTest.SystemMountPointsAreLeftOut` | unported | Not verified | Not run as a corresponding Rust regression. |

### `pdf/tests/pdf_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `PdfTest.PagesHaveTheirCountAndShownSize` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.ThumbnailUsesOnlyTheFirstPageAndHonorsRotation` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.PagesRenderAtAScaleAndInParts` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.TextHasItsCharactersAndBoxes` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.LinksGoToAPageOrAnAddress` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.TheOutlineIsATree` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.StandardFontsDrawWhateverFontsTheSystemHas` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.TurnedAndCroppedPagesShowTheirPositions` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.APasswordIsAskedForAndChecked` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.DamagedAndMissingFilesAreUnreadable` | unported | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.CallsFromSeveralThreadsTakeTurns` | unported | Not verified | Not run as a corresponding Rust regression. |

## Build files, descriptors and test fixtures

Upstream inputs retained in the inventory even when Cargo replaces CMake or an isolated fixture replaces a system service.

* `clients/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/CutefishClientsConfig.cmake.in`: Build/fixture mapping. Not a C++ runtime/CMake package; Cargo publishes the lawn-clients Rust crate instead.
* `clients/accounts/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/accounts/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `clients/appearance/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/audio/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/audio/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `clients/audio/tests/fake_audio_device.h`: Build/fixture mapping. Virtual/model/SPAs; comparable native hardware policy and virtual-device lifecycle not run. See clients/audio/README.md.
* `clients/audio/tests/pipewire.conf`: Build/fixture mapping. clients/audio/private-pipewire.conf starts an isolated daemon only; native daemon cannot bind in the cloud sandbox.
* `clients/audio/tests/test_stream.h`: Build/fixture mapping. Rust SPA/stream fixtures and optional private PipeWire daemon; no claim of live stream/meter parity.
* `clients/audio/tests/wireplumber-test.conf`: Build/fixture mapping. Full original session-manager policy not verified; core model and native bridge tested separately.
* `clients/bluez/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/bluez/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `clients/bluez/tests/fake_bluez.h`: Build/fixture mapping. clients/bluez/tests.rs serves typed original BlueZ endpoints on isolated zbus peers or a private broker. No real Bluetooth.
* `clients/display/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/display/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `clients/fprint/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/fprint/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `clients/networkmanager/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/networkmanager/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `clients/networkmanager/tests/fake_network_manager.h`: Build/fixture mapping. clients/networkmanager/tests.rs, original_wire_tests.rs and isolated support use typed synthetic devices and connections.
* `clients/packagekit/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/packagekit/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `clients/packagekit/tests/dbus-session.conf`: Build/fixture mapping. clients/tests/support and packagekit fixtures use a private no-activation daemon by default or explicit in-memory peers; never use the system PackageKit.
* `clients/powerprofiles/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/powerprofiles/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `clients/timedate/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/timedate/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `clients/upower/CMakeLists.txt`: Build/fixture mapping. Cargo workspace and clients/Cargo.toml replace upstream build targets; original C++ library targets are not exported.
* `clients/upower/tests/CMakeLists.txt`: Build/fixture mapping. Rust test target(s) in clients/Cargo.toml and source modules; see original-case table above rather than counting build targets.
* `files/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `files/CutefishFilesConfig.cmake.in`: Not verified. No packaging/fixture parity recorded.
* `files/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `files/tests/testing.h`: Not verified. No packaging/fixture parity recorded.
* `pdf/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `pdf/CutefishPdfConfig.cmake.in`: Not verified. No packaging/fixture parity recorded.
* `pdf/cutefish-pdf.map`: Not verified. No packaging/fixture parity recorded.
* `pdf/cutefish-pdf.thumbnailer.in`: Not verified. No packaging/fixture parity recorded.
* `pdf/pdfium-sources.cmake`: Not verified. No packaging/fixture parity recorded.
* `pdf/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `pdf/tests/data/protected.pdf`: Not verified. No packaging/fixture parity recorded.

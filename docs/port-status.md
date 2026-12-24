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
| `clients/networkmanager/client` | client.cpp, client.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/connections` | connections.cpp, connections.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/handler` | handler.cpp, handler.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/hotspot` | hotspot.cpp, hotspot.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/inet` | inet.cpp, inet.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/ip_utils` | ip_utils.cpp, ip_utils.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/network_model` | network_model.cpp, network_model.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/secret_reader` | secret_reader.cpp, secret_reader.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/text` | text.cpp, text.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/types` | types.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/variants` | variants.cpp, variants.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/vpn_schema` | vpn_schema.cpp, vpn_schema.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/vpn_utils` | vpn_utils.cpp, vpn_utils.h | Not verified | No verified Rust equivalent recorded. |
| `clients/networkmanager/wifi_utils` | wifi_utils.cpp, wifi_utils.h | Not verified | No verified Rust equivalent recorded. |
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

### `clients/accounts/tests/account_picture_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `AccountPictureTest.ListsThePresetFilesSorted` | Grouped fixture coverage | clients/accounts/account_picture.rs::presets. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountPictureTest.PicksOneOfThePresets` | Grouped fixture coverage | clients/accounts/account_picture.rs::presets. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountPictureTest.NoPresetsPickNothing` | Grouped fixture coverage | clients/accounts/account_picture.rs::presets. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountPictureColor.IsTheSameForOneUserName` | Grouped fixture coverage | clients/accounts/account_picture.rs::presets. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |

### `clients/accounts/tests/accounts_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `AccountsTest.ListsAccountsAndReadsTheirValues` | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountsTest.ASetValueShowsUntilTheServiceAnswers` | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountsTest.ARefusedValueGoesBack` | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountsTest.CreatesAndDeletesAccounts` | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `AccountsTest.AFailedCreationReportsTheServicesMessage` | Grouped fixture coverage | clients/tests/accounts.rs::accounts_list_reuse_update_and_rollback. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |

### `clients/audio/tests/audio_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `AudioTest.VolumeScale` | Numerical fixture tested | scale_and_balance: nonlinear conversion, NaN, clamping, relative levels, raising silent channels. See clients/audio/README.md. |
| `AudioTest.ParseProperties` | SPA/model fixture tested | parse_properties_from_real_spa_pod_bytes, spa_per_channel_precedes_scalar_in_both_orders: tagged SPA Props, exact stereo channel map, scalar precedence, nonfinite values, names and absent card. See clients/audio/README.md. |
| `AudioTest.ParseProfilesAndRoutes` | SPA/model fixture tested | profile_choice_is_deduplicated_and_availability_preserved and card_routes_are_filtered_and_profile_change_invalidates_active_route: profile selection, direction/device/profile filtering, active route invalidation. See clients/audio/README.md. |
| `AudioTest.DiscoveryAndModels` | Partial fixture coverage; native scenario not verified | discovery_and_models_filter_by_class_and_sort_initial_rows, filters_internal_and_dummy. Native discovery of a virtual sink is included in the private-daemon fixture. See clients/audio/README.md. |
| `AudioTest.VolumeAndMute` | Partial fixture coverage; native scenario not verified | scale_and_balance, plus private-daemon setting/reading back volume, mute, stereo channels, relative balance, and rejecting invalid channel requests. No physical or input-device writes were tested. See clients/audio/README.md. |
| `AudioTest.ExternalChanges` | Partial fixture coverage; native scenario not verified | Toolkit model data notification unit fixture; private daemon uses a second independent client to change volume/mute and waits for the first to observe them. See clients/audio/README.md. |
| `AudioTest.DefaultDevices` | Partial fixture coverage; native scenario not verified | Model and registry tests follow actual default node names and removal. Native metadata writes select configured sink/source; WirePlumber policy promotion into the current default is not daemon-tested here. See clients/audio/README.md. |
| `AudioTest.Hotplug` | Partial fixture coverage; native scenario not verified | hotplug_defaults_external_data_and_reused_id_notify verifies row lifecycle, order, serial reuse, changes. Private-daemon fixture creates and drops an ephemeral adapter; replacement default chosen by a policy manager is not exercised. See clients/audio/README.md. |
| `AudioTest.HardwareRoutes` | Partial fixture coverage; native scenario not verified | Native Device listeners/writes and saved route/profile PODs implemented; synthetic card/route fixtures exercise selection/invalidation, no actual or exported mock hardware-card transaction run. See clients/audio/README.md. |
| `AudioTest.StreamRouting` | Partial fixture coverage; native scenario not verified | defaults_and_streams_are_directional checks matching playback/sink and link removal. Native set-target metadata and bulk switching implemented; actual WirePlumber relink, stream mute/level, and capture routing not validated end to end. See clients/audio/README.md. |
| `AudioTest.Monitor` | Partial fixture coverage; native scenario not verified | peak_meter_decay_and_invalid_numbers runs supplied numerical samples. Native target-serial stream, sink/mic policy, bounds-checked Float32 reads implemented. No live capture, playback or generated test tone used. See clients/audio/README.md. |
| `AudioTest.Reconnect` | Native daemon scenario not verified | Session clears its backend/snapshot on disconnection and spaces retries one second apart. An actual stop/restart with a live monitor has not been run in the socket-restricted environment. See clients/audio/README.md. |
| `AudioTest.LastBackendComesAndGoes` | Partial fixture coverage; native scenario not verified | last_shared_session_releases_and_comes_back_without_connecting verifies weak reuse and drop over five cycles. Private daemon also opens, enumerates and drops a fresh native backend five times; no leak measurement. See clients/audio/README.md. |

### `clients/bluez/tests/manager_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `ManagerTest.AvailabilityDoesNotDependOnPower` | Grouped peer scenario | clients/bluez/tests.rs::availability_power_restart; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.PropertiesAndHotplug` | Grouped peer scenario | clients/bluez/tests.rs::properties_and_hotplug; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.RemovedChildObjectIsDropped` | Grouped peer scenario | clients/bluez/tests.rs::device_information_and_removed_child; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ModelKeepsOrder` | Grouped peer scenario | clients/bluez/tests.rs::model_filters_order_multiple_adapters; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ModelFilters` | Grouped peer scenario | clients/bluez/tests.rs::model_filters_order_multiple_adapters; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.DiscoveryOwnership` | Grouped peer scenario | clients/bluez/tests.rs::discovery_ownership_retry; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.PairTrustConnectForget` | Grouped peer scenario | clients/bluez/tests.rs::pair_default_trust_connect_forget; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.DeviceInformation` | Grouped peer scenario | clients/bluez/tests.rs::device_information_and_removed_child; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.PairThroughDefaultAgent` | Grouped peer scenario | clients/bluez/tests.rs::pair_default_trust_connect_forget; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.DisplayedCodeClosesWhenPaired` | Grouped peer scenario | clients/bluez/tests.rs::prompt_confirmation_validation_concurrent_cancel; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.FailedPairDoesNotTrust` | Grouped peer scenario | clients/bluez/tests.rs::failed_pair_does_not_trust; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ConnectFailureIsExplained` | Grouped peer scenario | clients/bluez/tests.rs::connect_failure_explained; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.DismissedPairingIsQuiet` | Grouped peer scenario | clients/bluez/tests.rs::dismissed_pairing_is_quiet; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ConfirmationAndValidation` | Grouped peer scenario | clients/bluez/tests.rs::prompt_confirmation_validation_concurrent_cancel, pincode_validation_and_rejected_authorization; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.CancellationAndConcurrentRequests` | Grouped peer scenario | clients/bluez/tests.rs::prompt_confirmation_validation_concurrent_cancel, pincode_validation_and_rejected_authorization; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.RestartAndPendingOperation` | Grouped peer scenario | clients/bluez/tests.rs::restart_ignores_old_pair_completion; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.ClosingPageCancelsPendingPair` | Grouped peer scenario | clients/bluez/tests.rs::closing_page_cancels_pending_pair; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.RejectForeignAgentCaller` | Grouped peer scenario | clients/bluez/tests.rs::agent_rejects_foreign_sender; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.SnapshotPreservesConcurrentEvents` | Grouped peer scenario | clients/bluez/tests.rs::snapshot_preserves_concurrent_events; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.InvalidatedPropertiesDoNotOverwriteNewSignals` | Grouped peer scenario | clients/bluez/tests.rs::invalidated_properties_do_not_overwrite_new_signals; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.RefreshOfRemovedObjectIsNotAnError` | Grouped peer scenario | clients/bluez/tests.rs::removed_object_refresh_is_quiet; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.FailedDiscoveryCanBeRetried` | Grouped peer scenario | clients/bluez/tests.rs::discovery_ownership_retry; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |
| `ManagerTest.MultipleAdapters` | Grouped peer scenario | clients/bluez/tests.rs::model_filters_order_multiple_adapters; protocol fixture with fake BlueZ, no real controller or adapter. See clients/bluez/PORTING.md. |

### `clients/display/tests/display_client_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `DisplayClientTest.RequestsNeedTheService` | Peer fixture tested | clients/display/tests.rs::private_bus_missing_service_never_returns_success; see clients/display/README.md for API-level differences. |
| `DisplayClientTest.SendsTheNightLight` | Peer fixture tested | clients/display/tests.rs::sends_the_night_light (exact NoReplyExpected flag); see clients/display/README.md for API-level differences. |
| `DisplayClientTest.CompletesWhenTheOperationFinishesAfterTheReply` | Peer fixture tested | clients/display/tests.rs::later_verdict_is_not_the_acceptance_reply; see clients/display/README.md for API-level differences. |
| `DisplayClientTest.CompletesWhenARejectionArrivesBeforeTheReply` | Peer fixture tested | clients/display/tests.rs::private_bus_early_operation_and_unrelated_result; see clients/display/README.md for API-level differences. |
| `DisplayClientTest.EachRequestGetsItsOwnResult` | Peer fixture tested | clients/display/tests.rs::each_concurrent_request_gets_its_own_result; see clients/display/README.md for API-level differences. |
| `DisplayClientTest.LosingTheServiceFailsWhatIsPending` | Peer fixture tested | clients/display/tests.rs::losing_service_fails_pending_request; see clients/display/README.md for API-level differences. |

### `clients/display/tests/output_model_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `OutputModelTest.StateRefreshKeepsRowsAndLayout` | Model fixture tested | clients/display/output_tests.rs::state_refresh_keeps_rows_and_layout; see clients/display/README.md for API-level differences. |
| `OutputModelTest.OnlyModeChangesNeedConfirmation` | Model fixture tested | clients/display/output_tests.rs::only_mode_changes_need_confirmation; see clients/display/README.md for API-level differences. |
| `OutputModelTest.MirroringThePrimaryHandsItToTheSource` | Model fixture tested | clients/display/output_tests.rs::mirroring_the_primary_hands_it_to_the_source; see clients/display/README.md for API-level differences. |
| `OutputModelTest.MirroringThePrimaryNeedsAnExtendedSource` | Model fixture tested | clients/display/output_tests.rs::mirroring_primary_needs_an_extended_source; see clients/display/README.md for API-level differences. |
| `OutputModelTest.SwitchingOffAMirrorSourceKeepsItsMirrorsOn` | Model fixture tested | clients/display/output_tests.rs::switching_off_mirror_source_keeps_mirrors_on; see clients/display/README.md for API-level differences. |
| `OutputModelTest.MirroringAMirrorSourceMovesItsMirrors` | Model fixture tested | clients/display/output_tests.rs::mirroring_mirror_source_moves_its_mirrors; see clients/display/README.md for API-level differences. |
| `OutputModelTest.SelectedResolutionAndRefreshStayConsistent` | Model fixture tested | clients/display/output_tests.rs::selected_resolution_and_refresh_stay_consistent; see clients/display/README.md for API-level differences. |
| `OutputModelTest.ExternalStateDoesNotBecomeAnEdit` | Model fixture tested | clients/display/output_tests.rs::external_state_does_not_become_an_edit; see clients/display/README.md for API-level differences. |
| `OutputModelTest.RecommendationsFollowTheCompositor` | Model fixture tested | clients/display/output_tests.rs::recommendations_follow_the_compositor; see clients/display/README.md for API-level differences. |
| `OutputModelTest.ScreensAreNamedForPeople` | Model fixture tested | clients/display/output_tests.rs::screens_are_named_for_people; see clients/display/README.md for API-level differences. |
| `OutputModelTest.RotationsMapBothWays` | Model fixture tested | clients/display/output_tests.rs::rotations_map_both_ways; see clients/display/README.md for API-level differences. |

### `clients/fprint/tests/fprint_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `FprintTest.ReadsTheReaderAndTheStoredFingers` | Grouped fixture coverage | clients/tests/fprint.rs::reader_list_remove_errors_and_empty. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.NoReaderMeansNotAvailable` | Grouped fixture coverage | clients/tests/fprint.rs::no_device_or_service. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.NoReaderWithoutTheService` | Grouped fixture coverage | clients/tests/fprint.rs::no_device_or_service. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.NoStoredFingersIsNotAnError` | Grouped fixture coverage | clients/tests/fprint.rs::reader_list_remove_errors_and_empty. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.DeletingClaimsTheReaderAndGivesItBack` | Grouped fixture coverage | clients/tests/fprint.rs::reader_list_remove_errors_and_empty. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.DeletingWhileTheReaderIsBusyFails` | Grouped fixture coverage | clients/tests/fprint.rs::reader_list_remove_errors_and_empty. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.EnrollmentFollowsTheScans` | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_progress_and_release. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.EnrollmentRefusedByPolkitGivesTheReaderBack` | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.EnrollmentOnABusyReaderFails` | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.EnrollmentReportsWhyItFailed` | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.CancellingStopsTheEnrollmentAndGivesTheReaderBack` | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `FprintTest.DroppingAnEnrollmentGivesTheReaderBack` | Grouped fixture coverage | clients/tests/fprint.rs::enrollment_errors_cancel_drop. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |

### `clients/networkmanager/tests/client_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `ClientTest.ListsNetworksByName` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.HiddenAccessPointJoinsOnceNamed` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.RowStaysWhileItsAccessPointsChange` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.AgedOutNetworkStaysUntilScansMissIt` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.RememberedNetworkIsJoinedOnceScanned` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.UnreadableProfileStillShowsItsNetworkInUse` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.JoiningSendsATypedPartialProfile` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.FailedJoinIsForgotten` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.EnterpriseJoinSendsOnlyTheSignIn` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.HiddenNetworkIsSpeltOut` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.UpdateKeepsWhatItDoesNotChange` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.IpSettingsAreSavedAndReapplied` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.ScansOnlyDevicesThatCan` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.SwitchesGoToNetworkManager` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.DisconnectingAWiredProfileLeavesEthernetOn` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.HotspotKeepsOneProfile` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.HotspotThatNeverComesUpIsReported` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.HotspotGoneBeforeReplyIsReported` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.HotspotNamesTheNetworkItWouldEnd` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.VpnRowsFollowTheirState` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.RejectedActivationShowsTheMissingVpnPluginWithoutAProfileChange` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.VpnFailureIsReported` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.VpnFormIsSavedInTheProfile` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.WireGuardReadsBackFromDBus` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.VpnAddedByHandIsPrivate` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.WireGuardImportsAsPrivateAndManual` | Not verified | Not run as a corresponding Rust regression. |
| `ClientTest.ReloadsAfterRestart` | Not verified | Not run as a corresponding Rust regression. |

### `clients/networkmanager/tests/ip_utils_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `IpUtils.ReadsAnAutomaticProfile` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.ReadsAManualProfile` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.PrefersDnsData` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.ChecksTheForm` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.ChecksIpv6` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.WritesAManualSetup` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.KeepsFurtherAddresses` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.WritesNameServers` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.AutomaticDnsOfAnIpv6OnlyProfile` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.WritesDnsDataWhereItCameFrom` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.TurnsAFamilyOff` | Not verified | Not run as a corresponding Rust regression. |
| `IpUtils.RefusesAnIncompleteForm` | Not verified | Not run as a corresponding Rust regression. |

### `clients/networkmanager/tests/secret_reader_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `SecretReaderTest.DismissedPromptAnswersWithNothing` | Not verified | Not run as a corresponding Rust regression. |

### `clients/networkmanager/tests/vpn_schema_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `VpnSchema.EveryKindHasAServerField` | Not verified | Not run as a corresponding Rust regression. |
| `VpnSchema.RequiredFieldsAreChecked` | Not verified | Not run as a corresponding Rust regression. |
| `VpnSchema.OpenVpnRoundTrip` | Not verified | Not run as a corresponding Rust regression. |
| `VpnSchema.KeysTheFormDoesNotKnowStay` | Not verified | Not run as a corresponding Rust regression. |
| `VpnSchema.PppOptionsAreInvertedAndExclusive` | Not verified | Not run as a corresponding Rust regression. |
| `VpnSchema.SstpDefaultsAreYes` | Not verified | Not run as a corresponding Rust regression. |
| `VpnSchema.LegacyTypeKeysFollowTheFlags` | Not verified | Not run as a corresponding Rust regression. |
| `VpnSchema.FortiOtpFlagsAreNumbers` | Not verified | Not run as a corresponding Rust regression. |
| `VpnSchema.ConditionsAcceptTheEmptyValue` | Not verified | Not run as a corresponding Rust regression. |

### `clients/networkmanager/tests/vpn_utils_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `VpnUtilsTest.ReadsInstalledPlugins` | Not verified | Not run as a corresponding Rust regression. |
| `VpnUtilsTest.UserNames` | Not verified | Not run as a corresponding Rust regression. |
| `VpnUtilsTest.KindsByHand` | Not verified | Not run as a corresponding Rust regression. |
| `VpnUtilsTest.WireGuardByHand` | Not verified | Not run as a corresponding Rust regression. |
| `VpnUtilsTest.WireGuardSearchDomainsSurviveSaves` | Not verified | Not run as a corresponding Rust regression. |
| `VpnUtilsTest.Failures` | Not verified | Not run as a corresponding Rust regression. |
| `VpnUtilsTest.ReadsWireGuard` | Not verified | Not run as a corresponding Rust regression. |
| `VpnUtilsTest.RejectsWhatIsNotWireGuard` | Not verified | Not run as a corresponding Rust regression. |

### `clients/networkmanager/tests/wifi_utils_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `WifiUtils.SsidLabels` | Not verified | Not run as a corresponding Rust regression. |
| `WifiUtils.HiddenSsids` | Not verified | Not run as a corresponding Rust regression. |
| `WifiUtils.Security` | Not verified | Not run as a corresponding Rust regression. |
| `WifiUtils.Secrets` | Not verified | Not run as a corresponding Rust regression. |
| `WifiUtils.Strength` | Not verified | Not run as a corresponding Rust regression. |
| `WifiUtils.SsidBytesCutOnACharacter` | Not verified | Not run as a corresponding Rust regression. |
| `WifiUtils.StandardFromInformationElements` | Not verified | Not run as a corresponding Rust regression. |

### `clients/packagekit/tests/updates_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `UpdatesTest.LoadsWithoutFetchingTheLists` | Verified on D-Bus peer | clients/tests/packagekit.rs::loads_without_fetching_lists. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.ChecksAfterFetchingTheLists` | Verified on D-Bus peer | clients/tests/packagekit.rs::checks_after_fetching_lists. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AFailedRefreshIsAnError` | Verified on D-Bus peer | clients/tests/packagekit.rs::failed_refresh_is_error. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.InstallsDownloadingThenInstalling` | Verified on D-Bus peer | clients/tests/packagekit.rs::installs_downloading_then_installing. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.ADismissedPasswordPromptLeavesTheUpdatesAvailable` | Verified on D-Bus peer | clients/tests/packagekit.rs::dismissed_prompt_preserves_updates. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AStoppedUpdateIsAvailableAgain` | Verified on D-Bus peer | clients/tests/packagekit.rs::stopped_update_available_again. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.FollowsAnUpdateAlreadyRunning` | Verified on D-Bus peer | clients/tests/packagekit.rs::follows_active_update. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AnUpdateGoneBeforeItIsFollowedIsNoInstall` | Verified on D-Bus peer | clients/tests/packagekit.rs::vanished_update_not_installed. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AFailedBackgroundCheckChangesNothing` | Verified on D-Bus peer | clients/tests/packagekit.rs::failed_background_check_changes_nothing. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.ACheckTakesOverFromABackgroundOne` | Verified on D-Bus peer | clients/tests/packagekit.rs::check_takes_over_background. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.InstallsAPackageTheListsKnow` | Verified on D-Bus peer | clients/tests/packagekit.rs::installs_known_package. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.InstallsOnlyThePackageOfThisArchitecture` | Verified on D-Bus peer | clients/tests/packagekit.rs::native_arch_only. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.AnInstalledPackageIsInstalledAtOnce` | Verified on D-Bus peer | clients/tests/packagekit.rs::already_installed. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.FetchesTheListsOnceForAnUnknownName` | Verified on D-Bus peer | clients/tests/packagekit.rs::fetches_once_for_unknown_name. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.ANameNoSourceHasIsUnavailable` | Verified on D-Bus peer | clients/tests/packagekit.rs::unavailable_then_retried. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.AFailedFetchIsAnError` | Verified on D-Bus peer | clients/tests/packagekit.rs::failed_package_fetch_is_error. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.ADismissedPasswordPromptOrAStopIsIdleAgain` | Verified on D-Bus peer | clients/tests/packagekit.rs::dismissed_or_stopped_install_returns_idle. Original regression on a private paired D-Bus transport; real broker not run. |
| `InstallerTest.NothingStopsItWhileThePasswordIsAskedFor` | Verified on D-Bus peer | clients/tests/packagekit.rs::cannot_cancel_password_prompt. Original regression on a private paired D-Bus transport; real broker not run. |
| `UpdatesTest.AvailabilityFollowsTheDaemon` | Verified on D-Bus peer | clients/tests/packagekit.rs::availability_follows_daemon. Original regression on a private paired D-Bus transport; real broker not run. |

### `clients/powerprofiles/tests/power_profiles_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `PowerProfilesTest.ReadsTheProfiles` | Verified on D-Bus peer | clients/tests/time_power.rs::reads_the_profiles; fake service, typed messages. Default private-daemon path not executed on this host. |
| `PowerProfilesTest.AChosenProfileShowsAtOnce` | Verified on D-Bus peer | clients/tests/time_power.rs::a_chosen_profile_shows_at_once; fake service, typed messages. Default private-daemon path not executed on this host. |
| `PowerProfilesTest.ARefusedProfileGoesBack` | Verified on D-Bus peer | clients/tests/time_power.rs::a_refused_profile_goes_back; fake service, typed messages. Default private-daemon path not executed on this host. |
| `PowerProfilesTest.FollowsTheDaemon` | Verified on D-Bus peer | clients/tests/time_power.rs::follows_the_daemon; fake service, typed messages. Default private-daemon path not executed on this host. |

### `clients/timedate/tests/time_date_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `TimeDateTest.ReadsAtOnceAndFollowsChanges` | Verified on D-Bus peer | clients/tests/time_power.rs::reads_at_once_and_follows_changes; fake service, typed messages. Default private-daemon path not executed on this host. |
| `TimeDateTest.SetsTheTimezone` | Verified on D-Bus peer | clients/tests/time_power.rs::sets_the_timezone; fake service, typed messages. Default private-daemon path not executed on this host. |

### `clients/upower/tests/upower_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `UPowerTest.ReadyWithoutABattery` | Grouped fixture coverage | clients/tests/upower.rs::login_and_absent_and_shared. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.BatteryStatusReadsAndFollowsTheService` | Grouped fixture coverage | clients/tests/upower.rs::powered_session_follows_services. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.ThePowerSourceFollowsUPower` | Grouped fixture coverage | clients/tests/upower.rs::powered_session_follows_services. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.WithoutASessionBusTheDisplayDeviceIsRead` | Grouped fixture coverage | clients/tests/upower.rs::login_and_absent_and_shared. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.WithoutASessionBusOrABatteryNothingIsAvailable` | Grouped fixture coverage | clients/tests/upower.rs::login_and_absent_and_shared. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.SharedStatusIsOneWhileHeld` | Grouped fixture coverage | clients/tests/upower.rs::login_and_absent_and_shared. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.DeviceReadsItsChargeLimit` | Grouped fixture coverage | clients/tests/upower.rs::device_threshold_and_history. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.EnablingTheChargeLimitMayAskAndAnnouncesIt` | Grouped fixture coverage | clients/tests/upower.rs::device_threshold_and_history. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.HistoryComesBackAsSamples` | Grouped fixture coverage | clients/tests/upower.rs::device_threshold_and_history. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |
| `UPowerTest.HistoryOfAMissingDeviceIsEmpty` | Grouped fixture coverage | clients/tests/upower.rs::device_threshold_and_history. Scenario exercised inside a grouped Rust regression; not an assertion-for-assertion port. |

### `files/tests/copy_conflict_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `CopyConflictTest.SkippingAnExistingFileTransfersNoBytes` | Not verified | Not run as a corresponding Rust regression. |
| `CopyConflictTest.AFileAppearingDuringCopyStillRequiresConfirmation` | Not verified | Not run as a corresponding Rust regression. |
| `CopyConflictTest.MtpUsesTheFinalNameFromTheFirstWrite` | Not verified | Not run as a corresponding Rust regression. |
| `CopyConflictTest.CancelingAnMtpCopyRemovesOnlyTheNewFile` | Not verified | Not run as a corresponding Rust regression. |

### `files/tests/files_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `FilesTest.PathsAndUrls` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.EnumerationAndMetadata` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CopyRecursiveSymlinksAndPermissions` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.Conflicts` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.DirectoryConflictPreservesDestination` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ApplicationBundleConflictReplacesItWhole` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ASharedFolderGetsGroupWritableItems` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SelfAndDescendantProtection` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ReplacingAFolderThatHoldsTheSourceIsRefused` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.DestinationSymlinkIsNotFollowed` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CancellationCleansStaging` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CancelBeforeMutation` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SizeDoesNotFollowSymlinks` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SparseLargeFile` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.DataAroundHolesCopiesExactly` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SpecialFilesRejected` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.RemoveStopsAtMounts` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.RenameToANewCaseWhereNamesIgnoreCase` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.MovingAHardLinkOntoItsTwinIsRefused` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.PermissionErrors` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashRestoreAndConflicts` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashRecursiveDuplicateAndEmpty` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashForgetsCachedDirectorySizes` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.LongTrashNameAndOrphanMetadata` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.RestoreRecreatesFolder` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.MalformedTrashInfo` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashInfoThatIsNoFile` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.VolumeTrashListsRestoresAndEmpties` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.VolumeTrashKeepsItemsOnVolume` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashMonitorSeesVolumes` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashWatchesOnlyVolumesThatCanHoldOne` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashMonitorBacksOffFailingWatch` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashOnAnotherFilesystem` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TrashListingFollowsVolumes` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.WatcherAndStableModel` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SearchFindsNamesAtAnyDepth` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SearchStopsWhenAFolderOpens` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.RefreshDetectsChangedContents` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.SniffsTypesByNameAndContents` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ListingDetectsEveryType` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ListedNamesMatchTheirUrls` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.LargeListingHasEveryFileOnce` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ModelFollowsChangesBetweenUnchangedRows` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ModelKeepsRowsForCollidingNames` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.WatcherIgnoresUnrelatedSiblings` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.WatcherFollowsRecreatedDirectory` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.WatcherDirectoryRemoval` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.MissingDirectoryReportsOnce` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.StaleListingAndDestruction` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.AsynchronousTasksAndPaste` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ConflictResolutionAppliesToAll` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.DuplicateConflictAnswerIsRefused` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.PasteIntoOwnFolderDuplicatesWithoutAsking` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.AsynchronousConflictAndCancel` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.AdministratorFolderAsksBeforeTheHelper` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerTrashUndo` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerTrashRedo` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerCopyUndo` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerMergeHasNoUndo` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerMoveUndo` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerRenameAndMkdirUndo` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerFailedUndoIsDropped` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ControllerEmptyTrashForgetsRestores` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CrossDeviceMove` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.ProgressIncludesTotalsAndCurrentPath` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.CopyThatCannotFitFailsBeforeWriting` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.PreparationSharesCancellation` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TaskDestructionWhileWaiting` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.AsynchronousErrorsAndMkdir` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.LinkDrop` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.LinkDoesNotReplaceWhatItPointsTo` | Not verified | Not run as a corresponding Rust regression. |
| `FilesTest.TypeDescriptionsAndIcons` | Not verified | Not run as a corresponding Rust regression. |

### `files/tests/mime_sniffer_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `MimeSnifferTest.LocalDirectoryDeletesSystemGlobs` | Not verified | Not run as a corresponding Rust regression. |

### `files/tests/thumbnailers_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `ThumbnailersTest.RunsInstalledThumbnailer` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.ApplicationBundlesGoToTheirThumbnailer` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.ImagesStayInProcess` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.MediaGoStraightToTheThumbnailer` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.FontsGetAPageWithTheirLetters` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.CachedThumbnailsAreReadWithoutGenerating` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.TruncatedCacheEntryIsNotServed` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.FailureIsRemembered` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.HangingThumbnailerIsStopped` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.SkipsMissingPrograms` | Not verified | Not run as a corresponding Rust regression. |
| `ThumbnailersTest.PicksUpNewThumbnailers` | Not verified | Not run as a corresponding Rust regression. |

### `files/tests/volume_manager_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `VolumeManagerTest.LifecycleAndOperations` | Not verified | Not run as a corresponding Rust regression. |
| `VolumeManagerTest.EncryptedVolumeUnlocksMountsAndLocks` | Not verified | Not run as a corresponding Rust regression. |
| `VolumeManagerTest.SystemMountPointsAreLeftOut` | Not verified | Not run as a corresponding Rust regression. |

### `pdf/tests/pdf_test.cpp`

| Original case | Status | Rust test / evidence |
|---|---|---|
| `PdfTest.PagesHaveTheirCountAndShownSize` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.ThumbnailUsesOnlyTheFirstPageAndHonorsRotation` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.PagesRenderAtAScaleAndInParts` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.TextHasItsCharactersAndBoxes` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.LinksGoToAPageOrAnAddress` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.TheOutlineIsATree` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.StandardFontsDrawWhateverFontsTheSystemHas` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.TurnedAndCroppedPagesShowTheirPositions` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.APasswordIsAskedForAndChecked` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.DamagedAndMissingFilesAreUnreadable` | Not verified | Not run as a corresponding Rust regression. |
| `PdfTest.CallsFromSeveralThreadsTakeTurns` | Not verified | Not run as a corresponding Rust regression. |

## Build files, descriptors and test fixtures

Upstream inputs retained in the inventory even when Cargo replaces CMake or an isolated fixture replaces a system service.

* `clients/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/CutefishClientsConfig.cmake.in`: Not verified. No packaging/fixture parity recorded.
* `clients/accounts/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/accounts/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/appearance/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/audio/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/audio/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/audio/tests/fake_audio_device.h`: Not verified. No packaging/fixture parity recorded.
* `clients/audio/tests/pipewire.conf`: Not verified. No packaging/fixture parity recorded.
* `clients/audio/tests/test_stream.h`: Not verified. No packaging/fixture parity recorded.
* `clients/audio/tests/wireplumber-test.conf`: Not verified. No packaging/fixture parity recorded.
* `clients/bluez/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/bluez/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/bluez/tests/fake_bluez.h`: Not verified. No packaging/fixture parity recorded.
* `clients/display/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/display/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/fprint/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/fprint/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/networkmanager/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/networkmanager/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/networkmanager/tests/fake_network_manager.h`: Not verified. No packaging/fixture parity recorded.
* `clients/packagekit/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/packagekit/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/packagekit/tests/dbus-session.conf`: Not verified. No packaging/fixture parity recorded.
* `clients/powerprofiles/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/powerprofiles/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/timedate/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/timedate/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/upower/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
* `clients/upower/tests/CMakeLists.txt`: Not verified. No packaging/fixture parity recorded.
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

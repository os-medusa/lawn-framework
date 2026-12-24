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
| `files/applications_folder` | applications_folder.cpp | Ported Files module | src/applications_folder.rs; src/operations.rs; src/task.rs. Explicit ApplicationsFolder configuration and injectable D-Bus connection; helper errors typed then mapped to io::Error, once-only authorization integrated with task callback. Native privileges not exercised. |
| `files/applications_folder_p` | applications_folder_p.h | Ported Files module | src/applications_folder.rs; src/operations.rs; src/task.rs. Explicit ApplicationsFolder configuration and injectable D-Bus connection; helper errors typed then mapped to io::Error, once-only authorization integrated with task callback. Native privileges not exercised. |
| `files/async_p` | async_p.cpp, async_p.h | Adapted Files module | src/model.rs; src/task.rs; Lawn Toolkit base/thread_pool.rs. Toolkit ThreadPool owns background jobs/loop delivery; scoped parallel metadata helpers and worker cancellation replace C++ runOnFreeThreads; execution API not source-identical. |
| `files/background_release` | background_release.h | Adapted Files module | src/model.rs::release_in_background; Lawn Toolkit base/thread_pool.rs. Owned Rust values released using background Toolkit pool; no C++ shared pointer ABI. |
| `files/directory_lister` | directory_lister.cpp, directory_lister.h | Ported Files module | src/model.rs::DirectoryLister. Rc owner loop, Arc<Vec<FileItem>>, signals/worker generations and explicit refresh; thread-safe preparer and injected TrashStore. See test crosswalk for exact coverage gaps. |
| `files/directory_model` | directory_model.cpp, directory_model.h | Adapted Files module | src/model.rs::DirectoryModel. Rust row snapshots and signals; rename via TaskController; not C++ PersistentIndex/pointer API. |
| `files/error` | error.cpp, error.h | Adapted Files module | src/url.rs::errno; src/task.rs::TaskError; src/applications_folder.rs::HelperError. Synchronous calls return std::io::Result; Task/Helper carry structured code, subject/path and message. io::Error paths/text are not universally identical to C++ Failure. |
| `files/file_enumerator` | file_enumerator.cpp, file_enumerator.h | Adapted Files module | src/listing.rs::FileEnumerator; src/trash.rs::TrashStore. File enumeration/search/size use Rust URLs/Path and OperationContext; TrashStore supplies merged trash enumeration instead of overloaded global static functions. |
| `files/file_item` | file_item.cpp, file_item.h | Adapted Files module | src/listing.rs::FileItem; listing helpers; src/trash.rs::TrashStore::item. Native byte metadata, file type/icon/description/size/time, standard folder icons, display-name/icon/target-URL overrides, null and most_local_url API. FileItemListProperties class changed to free functions; trash URL metadata uses explicit store API where needed. |
| `files/file_path` | file_path.cpp, file_path.h | Ported Files module | src/url.rs::FilePath. OsStr / Path preserves Unix bytes, fallible constructors and child validation. |
| `files/file_system_url` | file_system_url.cpp, file_system_url.h | Ported Files module | src/url.rs::FileSystemUrl; src/trash.rs::TrashStore::pinned_path. Native-byte local and trash URL resolution, strict scheme/authority/name checks; explicit home and uid resolution. |
| `files/file_watcher` | file_watcher.cpp, file_watcher.h | Adapted Files module | src/model.rs::FileWatcher; Lawn Toolkit base/file_watcher.rs. Framework list of paths/name filters and mount table watcher over Toolkit FileWatch; no duplicate inotify backend. |
| `files/local_file_system` | local_file_system.cpp, local_file_system.h | Adapted Files module | src/operations.rs::LocalFileSystem; src/listing.rs::FileEnumerator; src/trash.rs::TrashStore. Blocking copy/link/move/mkdir/remove become Result<Option<PathBuf>> or io::Result; enumeration/size/trash as separate services. can_change uses permission/helper logic; enumeration/size/trash source-level names are split across Rust modules. |
| `files/mime_sniffer` | mime_sniffer.cpp | Partial (Toolkit Blockers) Files module | src/mime.rs; Lawn Toolkit base/mime_detection.rs. Core sniffing delegated to pinned Toolkit. __NOGLOBS__ deleteall compatibility: 7 of 11 original samples match; other 4 explicitly rerun and fail. No custom duplicate sniffer. All 22 original sample cases exercised; 20 match, callgrind.out.1 and archive.tar.gz differ in pinned Toolkit on this host; exact regression fails until Toolkit compatibility is available. |
| `files/mime_sniffer_p` | mime_sniffer_p.h | Partial (Toolkit Blockers) Files module | src/mime.rs; Lawn Toolkit base/mime_detection.rs. Core sniffing delegated to pinned Toolkit. __NOGLOBS__ deleteall compatibility: 7 of 11 original samples match; other 4 explicitly rerun and fail. No custom duplicate sniffer. All 22 original sample cases exercised; 20 match, callgrind.out.1 and archive.tar.gz differ in pinned Toolkit on this host; exact regression fails until Toolkit compatibility is available. |
| `files/mime_types` | mime_types.cpp, mime_types.h | Ported Files module | src/mime.rs; Lawn Toolkit base/mime_database.rs and mime_detection.rs. Reuse canonical aliases/inheritance/data and filename detection/icon API; Files implements localized XML description metadata. |
| `files/operation_context` | operation_context.cpp, operation_context.h | Adapted Files module | src/operations.rs::OperationContext; src/task.rs shared worker context. Arc<AtomicBool>, borrowed callback lifetimes, byte/file/allocated progress and authorization state; replaces mutable C++ shared flags. |
| `files/path_utils_p` | path_utils_p.h | Adapted Files module | src/url.rs; src/linux.rs; src/operations.rs; src/trash.rs. Native Unix path bytes and held directory handles; validated relative path components. |
| `files/posix_p` | posix_p.h | Adapted Files module | src/linux.rs; src/operations.rs; src/trash.rs. Owned File handles and libc statx/rename/fs operations; fail closed when mount-root cannot be determined. Actual namespace mount tests blocked. |
| `files/task` | task.cpp, task.h | Adapted Files module | src/task.rs::Task/TaskController/TaskRequest/TaskResult/TaskProgress. Rc Task tied to Toolkit EventLoop, typed operations, one cancellation/authorization worker, Result/state signals and history; no raw pointer ABI. |
| `files/thumbnails/md5_p` | md5_p.cpp, md5_p.h | Delegated Files module | Lawn Toolkit ui/thumbnail_cache.rs cache_name/file_uri; src/thumbnails/mod.rs. Toolkit owns MD5 key and cache state; no framework MD5 implementation. |
| `files/thumbnails/thumbnail_cache` | thumbnail_cache.cpp, thumbnail_cache.h | Partial Files module | src/thumbnails/mod.rs::ThumbnailCache; Lawn Toolkit ui/thumbnail_cache.rs. Native bitmap decoding/cache and external generation routed. Toolkit cannot publish externally generated success/fail or non-generating validated cached read; cached_thumbnail returns explicit unavailable, external Thumbnail.path None. |
| `files/thumbnails/thumbnailers` | thumbnailers.cpp | Partial Files module | src/thumbnails/descriptors.rs; src/thumbnails/mod.rs. Descriptor discovery/selection, token substitutions, isolated external process timeout and image decoding. Font page supports injected glyph renderer and opt-in genuine GPUI Fast/Lawn text-system backend (font-previews); pinned Latin face page composition passes headlessly. Arabic-only primary-face selection remains unsupported (rejected, not substituted); external cache publication unavailable. |
| `files/thumbnails/thumbnailers_p` | thumbnailers_p.h | Partial Files module | src/thumbnails/descriptors.rs; src/thumbnails/mod.rs. Descriptor discovery/selection, token substitutions, isolated external process timeout and image decoding. Font page supports injected glyph renderer and opt-in genuine GPUI Fast/Lawn text-system backend (font-previews); pinned Latin face page composition passes headlessly. Arabic-only primary-face selection remains unsupported (rejected, not substituted); external cache publication unavailable. |
| `files/trash` | trash.cpp | Adapted Files module | src/trash.rs::TrashStore; src/linux.rs; src/operations.rs. Store object carries configurable mount table/home; trash/restore/remove/empty and metadata, held directory guards; actual namespace trash filesystem test remains blocked. |
| `files/trash_directory` | trash_directory.cpp | Adapted Files module | src/trash.rs; src/url.rs. Mount discovery, bin IDs, freedesktop info/timestamps and dedup, watch plan, protected restore routing; explicit injection tests. |
| `files/trash_directory_p` | trash_directory_p.h | Adapted Files module | src/trash.rs; src/url.rs. Mount discovery, bin IDs, freedesktop info/timestamps and dedup, watch plan, protected restore routing; explicit injection tests. |
| `files/trash_monitor` | trash_monitor.cpp, trash_monitor.h | Adapted Files module | src/trash_monitor.rs::TrashMonitor; src/model.rs::FileWatcher. Worker discovers watches and updates empty property; exponential retry. Original timed failure-backoff case subsequently tested in all-reviewed.log. |
| `files/url` | url.cpp, url.h | Adapted Files module | src/url.rs::Url; Lawn Toolkit base/url.rs percent encoders. Files-specific byte-preserving URL operations, using Toolkit escaping; no C++ value ABI. |
| `files/volume_manager` | volume_manager.cpp, volume_manager.h | Ported Files module | src/volume.rs::VolumeManager/Volume; lawn-framework-common::delivery. Original UDisks names/interfaces, PathBuf device/mountpoint bytes, unique-owner pinning, serialized drive operations and generation-safe callbacks. All hardware fake. |
| `pdf/document` | document.cpp, document.h | Rust implementation; native verified | pdf/src/lib.rs, pdf/src/ffi.rs; construction, geometry, render/text/cache/links/outline/find and position; Rust errors/ownership replace C++ ABI. |
| `pdf/system_fonts` | system_fonts.cpp | Rust implementation; native verified | pdf/src/fonts.rs and generated Fontconfig bindings; real SFNT/LRU and synthetic TTC tests, system font fallback; only Linux x86_64 ABI verified. |
| `pdf/system_fonts_p` | system_fonts_p.h | Rust implementation; native verified | pdf/src/fonts.rs; private PDFium FontInfo callback and Fontconfig adapter, including selected TTC face; see pdf/PORT.md. |
| `pdf/thumbnailer` | thumbnailer.cpp | Rust implementation; native verified | pdf/src/bin/lawn-pdf-thumbnailer.rs; headless PNG, local filenames and explicit failure. Descriptor→subprocess→real PDFium covered by Files integration. |

## Original tests

23 source test files, 275 named cases.

**Evidence classes** (mutually exclusive per original case): **direct** = the corresponding main behavior asserted at its stated boundary (may be paired D-Bus, not a broker); **grouped** = a larger Rust fixture exercises the scenario, not an assertion-for-assertion port; **partial** = a model, subset, or simulated event instead of the full scenario; **blocked** = no matching full scenario could run because of an identified external constraint; **unported** = no mapped passing test evidence. Counts are original case rows, not Rust functions or claims about hardware.

| Area | Direct | Grouped | Partial | Blocked | Unported | Total |
|---|---:|---:|---:|---:|---:|---:|
| clients | 71 | 91 | 10 | 1 | 0 | 173 |
| files | 36 | 43 | 8 | 4 | 0 | 91 |
| pdf | 11 | 0 | 0 | 0 | 0 | 11 |
| All | 118 | 134 | 18 | 5 | 0 | 275 |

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
| `CopyConflictTest.SkippingAnExistingFileTransfersNoBytes` | direct | Direct Files fixture | files/tests/task.rs::skipping_existing_file_transfers_no_bytes; Ask conflict -> Skip exactly one, transferred byte count zero and existing destination preserved. Rust evidence: pass. |
| `CopyConflictTest.AFileAppearingDuringCopyStillRequiresConfirmation` | direct | Direct Files fixture | files/tests/task.rs::file_appearing_during_copy_requires_confirmation; Concurrent destination created within progress callback; confirmation received, KeepBoth preserves both contents. Rust evidence: pass. |
| `CopyConflictTest.MtpUsesTheFinalNameFromTheFirstWrite` | grouped | Grouped Files fixture | files/src/operations.rs::tests::mtp_final_name_and_cancel_only_owned_file; Forced MTP branch new name exists from progress; exact actual device not used. Rust evidence: pass. |
| `CopyConflictTest.CancelingAnMtpCopyRemovesOnlyTheNewFile` | grouped | Grouped Files fixture | files/src/operations.rs::tests::mtp_final_name_and_cancel_only_owned_file; Forced MTP path cancel removes owned output, preexisting file kept. Rust evidence: pass. |

### `files/tests/files_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `FilesTest.PathsAndUrls` | direct | Direct Files fixture | files/tests/files.rs::paths_and_urls; Cross-cutting native-byte paths, URL escaping, scheme restrictions, trash ID validation; adds invalid authority/query/fragment checks, not exact assertion replay. Rust evidence: pass. |
| `FilesTest.EnumerationAndMetadata` | direct | Direct Files fixture | files/tests/upstream_contract.rs::enumeration_and_metadata_contract; Exact central fixture: four hidden-visible entries, five-byte text, mtime and symlink flag, missing directory ENOENT. Rust evidence: pass. |
| `FilesTest.CopyRecursiveSymlinksAndPermissions` | direct | Direct Files fixture | files/tests/upstream_contract.rs::copy_recursive_tree_preserves_symlinks_and_permissions; Nested copy preserves data/mode, dangling and loop symlinks and external target symlink; deletion confined to copy. External pointer targets private temp fixture, not host file. Rust evidence: pass. |
| `FilesTest.Conflicts` | direct | Direct Files fixture | files/tests/upstream_contract.rs::copy_and_move_conflict_numbering_keeps_old_destination; Exact Fail/Skip/KeepBoth numbering through copy and move, content and staging absence verified. Rust evidence: pass. |
| `FilesTest.DirectoryConflictPreservesDestination` | grouped | Grouped Files fixture | files/tests/fileops.rs::nested_merge_cancellation_and_denied_read; Nested source/target merge preserves existing child, combined permission/cancellation regression. Rust evidence: pass. |
| `FilesTest.ApplicationBundleConflictReplacesItWhole` | grouped | Grouped Files fixture | files/tests/fileops.rs::shared_group_permissions_bundle_atomic_replace; Whole .app replacement removes obsolete item and retains newly copied bundle; group-sharing fixture combined. Rust evidence: pass. |
| `FilesTest.ASharedFolderGetsGroupWritableItems` | grouped | Grouped Files fixture | files/tests/fileops.rs::shared_group_permissions_bundle_atomic_replace; Checks copied contents 0575/0464, moved file 0664, original unmodified. Rust evidence: pass. |
| `FilesTest.SelfAndDescendantProtection` | partial | Partial Files fixture | files/tests/files.rs::self_and_overlap_hardlinks_merge; files/tests/task.rs::link_does_not_replace_what_it_points_to; Copy into descendant or ancestor refused, alias link replacing source refused; original self/root-removal scenarios not replayed. Rust evidence: pass. |
| `FilesTest.ReplacingAFolderThatHoldsTheSourceIsRefused` | grouped | Grouped Files fixture | files/tests/fileops.rs::public_item_overrides_and_nested_keep_both; Nested enclosing destination copy/Move Replace both EINVAL, original innermost content survives; Move KeepBoth succeeds to numbered outside destination. Rust evidence: pass. |
| `FilesTest.DestinationSymlinkIsNotFollowed` | grouped | Grouped Files fixture | files/tests/files.rs::conflicts_keep_skip_replace_and_race; Replace destination symlink while victim contents remain unchanged. Rust evidence: pass. |
| `FilesTest.CancellationCleansStaging` | grouped | Grouped Files fixture | files/tests/fileops.rs::nested_merge_cancellation_and_denied_read; Canceled Replace keeps preexisting destination and source, removes staging; combined test. Rust evidence: pass. |
| `FilesTest.CancelBeforeMutation` | grouped | Grouped Files fixture | files/tests/fileops.rs::canceled_before_mutation_and_permission_errors; files/tests/task.rs::task_destruction_waiting_and_cancel_before_mutation; Canceled copy/move/remove and Task mkdir before mutation. Rust evidence: pass. |
| `FilesTest.SizeDoesNotFollowSymlinks` | direct | Direct Files fixture | files/tests/upstream_contract.rs::size_counts_symlink_itself_and_cancel_aborts_scan; 52 logical bytes incl loop symlink; ctx bytes matches; canceled scan ECANCELED. Rust evidence: pass. |
| `FilesTest.SparseLargeFile` | grouped | Grouped Files fixture | files/tests/fileops.rs::sparse_file_across_five_gib_and_holes; 5 GiB+ tail, logical length/bytes, holes sampled and allocated blocks bounded. Rust evidence: pass. |
| `FilesTest.DataAroundHolesCopiesExactly` | direct | Direct Files fixture | files/tests/fileops.rs::dense_data_around_sparse_hole_round_trips; Dense head/tail bytes, 64 MiB zero gap, monotonic progress and allocation bound. Rust evidence: pass. |
| `FilesTest.SpecialFilesRejected` | grouped | Grouped Files fixture | files/tests/files.rs::cancel_cleans_staging_and_special_files; FIFO copy rejected ENOTSUP; combined cancel fixture. Rust evidence: pass. |
| `FilesTest.RemoveStopsAtMounts` | blocked | Blocked Files fixture | -; Production mount-boundary guard present; privileged/unprivileged namespace + nested mount not exercised here; do not count as ported case. Rust evidence: unrun. |
| `FilesTest.RenameToANewCaseWhereNamesIgnoreCase` | blocked | Blocked Files fixture | -; No actual case-insensitive filesystem mounted in cloud; two-step case-only rename implementation not validated against original filesystem fixture. Rust evidence: unrun. |
| `FilesTest.MovingAHardLinkOntoItsTwinIsRefused` | direct | Direct Files fixture | files/tests/upstream_contract.rs::moving_hard_link_onto_twin_rejects_without_mutation; Replace on hard-linked twin EINVAL and both original files remain. Rust evidence: pass. |
| `FilesTest.PermissionErrors` | grouped | Grouped Files fixture | files/tests/fileops.rs::canceled_before_mutation_and_permission_errors; files/tests/fileops.rs::nested_merge_cancellation_and_denied_read; Nonroot target permissions and unreadable source both return raw EACCES; latest regression after staging path error mapping fix. Rust evidence: pass. |
| `FilesTest.TrashRestoreAndConflicts` | grouped | Grouped Files fixture | files/tests/fileops.rs::trash_conflicts_duplicates_sizes_orphans_and_long_names; files/tests/fileops.rs::malformed_fifo_symlink_and_restore_replace; files/tests/files.rs::trash_restore_recreates_parent_and_rejects_hostile_info; Restore conflicts Fail/Skip/KeepBoth/Replace verified across fixtures; metadata cleanup. Rust evidence: pass. |
| `FilesTest.TrashRecursiveDuplicateAndEmpty` | grouped | Grouped Files fixture | files/tests/fileops.rs::trash_conflicts_duplicates_sizes_orphans_and_long_names; Duplicate directory trash locations, empty and info cleanup; subfolder depth differs. Rust evidence: pass. |
| `FilesTest.TrashForgetsCachedDirectorySizes` | grouped | Grouped Files fixture | files/tests/fileops.rs::trash_conflicts_duplicates_sizes_orphans_and_long_names; Restore and root remove invalidate cached item; nested remove keeps metadata; empty removes directorysizes. Rust evidence: pass. |
| `FilesTest.LongTrashNameAndOrphanMetadata` | grouped | Grouped Files fixture | files/tests/fileops.rs::trash_conflicts_duplicates_sizes_orphans_and_long_names; 250-character source round-trip and orphan trashinfo removed on empty. Rust evidence: pass. |
| `FilesTest.RestoreRecreatesFolder` | grouped | Grouped Files fixture | files/tests/files.rs::trash_restore_recreates_parent_and_rejects_hostile_info; files/tests/fileops.rs::volume_metadata_limits_duplicates_and_unsafe_paths; Missing original parent recreated for home and volume trash. Rust evidence: pass. |
| `FilesTest.MalformedTrashInfo` | grouped | Grouped Files fixture | files/tests/fileops.rs::malformed_fifo_symlink_and_restore_replace; Relative home .trashinfo path returns EINVAL; payload remains in trash until explicitly emptied. Rust evidence: pass. |
| `FilesTest.TrashInfoThatIsNoFile` | grouped | Grouped Files fixture | files/tests/fileops.rs::malformed_fifo_symlink_and_restore_replace; FIFO and symlink to it do not block listing; original metadata empty, restore returns EACCES; empty cleans entries. Rust evidence: pass. |
| `FilesTest.VolumeTrashListsRestoresAndEmpties` | direct | Direct Files fixture | files/tests/upstream_contract.rs::volume_trash_lists_restores_and_empties_contract; Synthetic ext4 mount with space-escaped mountinfo, duplicate alias, autofs/nfs exclusions, old/orphan/home rows, local time deletion timestamp, individual and bin list, orphan ENOENT, valid restore and empty cleanup. Rust evidence: pass. |
| `FilesTest.VolumeTrashKeepsItemsOnVolume` | partial | Partial Files fixture | files/tests/fileops.rs::volume_metadata_limits_duplicates_and_unsafe_paths; Outside absolute/traversal/symlink escape denied with errno, relative valid restores; original typed error text/path and broader absolute/relative cases missing. Rust evidence: pass. |
| `FilesTest.TrashMonitorSeesVolumes` | grouped | Grouped Files fixture | files/tests/models.rs::new_volume_trash_updates_monitor_and_listing; Synthetic eligible volume's trash creation/change/removal signals update monitor and listing. Rust evidence: pass. |
| `FilesTest.TrashWatchesOnlyVolumesThatCanHoldOne` | grouped | Grouped Files fixture | files/src/trash.rs::tests::only_eligible_volume_roots_get_watches; files/tests/fileops.rs::trash_on_another_filesystem_without_mounting; Exact central watch filtering with synthetic eligible ext4/vfat roots, inaccessible/tmpfs/remote/system roots excluded; EXDEV MTP/remote/eligible policy fixture. No namespace mount. Rust evidence: pass. |
| `FilesTest.TrashMonitorBacksOffFailingWatch` | direct | Direct Files fixture | files/tests/models.rs::trash_monitor_backs_off_failing_watch; Nonroot chmod000 trash files fixture, inotify mount table open event count 2–3 before 9.5s bound; exponential retry observed. Rust evidence: pass. |
| `FilesTest.TrashOnAnotherFilesystem` | direct | Direct Files fixture | files/tests/fileops.rs::trash_on_another_filesystem_without_mounting; Actual distinct /tmp and /dev/shm devices plus injected mountinfo: MTP deny, remote/home fallback, chmod0555 ext4 fallback, private/sticky/shared symlink and unwritable sticky policy, restore and empty/self-trash refusal. No new namespace mount; original fixture adapted to already existing filesystems. Rust evidence: pass. |
| `FilesTest.TrashListingFollowsVolumes` | grouped | Grouped Files fixture | files/tests/models.rs::new_volume_trash_updates_monitor_and_listing; DirectoryModel sees new volume trash and home item (counts 0→1→2→3); orphan has no original path, home original path and deletion time verified; monitor follows removal. Rust evidence: pass. |
| `FilesTest.WatcherAndStableModel` | grouped | Grouped Files fixture | files/tests/models.rs::stable_rows_and_invalid_names; Stable row lookup through add/edit, rename, delete and hidden file refresh; repeated completions; Rust model not C++ persistent-index ABI. Rust evidence: pass. |
| `FilesTest.SearchFindsNamesAtAnyDepth` | direct | Direct Files fixture | files/tests/models.rs::search_requeries_hidden_folder_and_returns_to_original_url; Original nested multiword search result sets, symlink loop ignored, hidden toggle, clearing query returns to original folder. Rust evidence: pass. |
| `FilesTest.SearchStopsWhenAFolderOpens` | grouped | Grouped Files fixture | files/tests/models.rs::search_stream_stale_list_and_drop; Open different folder while search in progress; stale results discarded. Rust evidence: pass. |
| `FilesTest.RefreshDetectsChangedContents` | direct | Direct Files fixture | files/tests/models.rs::refresh_detects_changed_contents; File type changes PDF-to-shellscript after rewrite; unchanged sibling retains PDF type. Rust evidence: pass. |
| `FilesTest.SniffsTypesByNameAndContents` | partial | Partial Files fixture | files/tests/mime_regressions.rs::upstream_sniffs_types_by_name_and_contents; files/tests/mime_regressions.rs::upstream_ambiguous_callgrind_text_man_page; files/tests/mime_regressions.rs::upstream_longest_compressed_tar_suffix; 20 of 22 original samples passed. Remaining two separate ignored regressions were explicitly run and failed (mime-regressions-blocked.log): callgrind.out.1 -> application/x-kcachegrind vs expected application/x-troff-man; archive.tar.gz -> application/gzip vs expected application/x-compressed-tar. Pinned Toolkit behavior; no duplicate sniffer. Across both MIME rows, three exact ignored regressions were explicitly run: 0 passed / 3 failed (mime-regressions-blocked.log). Rust evidence: mixed. |
| `FilesTest.ListingDetectsEveryType` | grouped | Grouped Files fixture | files/tests/models.rs::parallel_listing_detects_all_types_and_round_trips_names; 400 PDF/shell entries plus 11 byte-name fixtures, compare each detected MIME. Rust evidence: pass. |
| `FilesTest.ListedNamesMatchTheirUrls` | grouped | Grouped Files fixture | files/tests/models.rs::parallel_listing_detects_all_types_and_round_trips_names; Checks local/name/URI round-trip including literal escapes, Unicode and invalid bytes. Rust evidence: pass. |
| `FilesTest.LargeListingHasEveryFileOnce` | direct | Direct Files fixture | files/tests/models.rs::large_listing_has_every_file_once; 20,500 unique items; each expected URL; full item bitmap, no duplicate. Rust evidence: pass. |
| `FilesTest.ModelFollowsChangesBetweenUnchangedRows` | grouped | Grouped Files fixture | files/tests/models.rs::stable_rows_and_invalid_names; Retained row lookup across add/edit/remove in 60+ rows; Rust model API not C++ PersistentIndex. Rust evidence: pass. |
| `FilesTest.ModelKeepsRowsForCollidingNames` | grouped | Grouped Files fixture | files/tests/models.rs::stable_rows_and_invalid_names; Invalid UTF-8 filenames with colliding display text retain distinct URLs and row counts after mutations. Rust evidence: pass. |
| `FilesTest.WatcherIgnoresUnrelatedSiblings` | grouped | Grouped Files fixture | files/tests/models.rs::watcher_ignores_siblings_recreates_and_missing_once; Unrelated sibling creation not triggering lister completion; combined watcher test. Rust evidence: pass. |
| `FilesTest.WatcherFollowsRecreatedDirectory` | grouped | Grouped Files fixture | files/tests/models.rs::watcher_ignores_siblings_recreates_and_missing_once; Removed directory reopens and newly recreated content becomes visible; tests lister rather than manual raw watch reinstall. Rust evidence: pass. |
| `FilesTest.WatcherDirectoryRemoval` | grouped | Grouped Files fixture | files/tests/models.rs::watcher_ignores_siblings_recreates_and_missing_once; Previously listed removed path moves to existing parent without error; verifies sibling listing. Rust evidence: pass. |
| `FilesTest.MissingDirectoryReportsOnce` | grouped | Grouped Files fixture | files/tests/models.rs::watcher_ignores_siblings_recreates_and_missing_once; Explicit initial missing path error once after refresh; then can recover when recreated. Rust evidence: pass. |
| `FilesTest.StaleListingAndDestruction` | grouped | Grouped Files fixture | files/tests/models.rs::search_stream_stale_list_and_drop; Replaces running listing/search with new folder and drops active lister safely. Rust evidence: pass. |
| `FilesTest.AsynchronousTasksAndPaste` | direct | Direct Files fixture | files/tests/task.rs::asynchronous_tasks_and_paste; Async copy/cut conflict KeepBoth, rename start twice emits once, delete subtree. Rust evidence: pass. |
| `FilesTest.ConflictResolutionAppliesToAll` | grouped | Grouped Files fixture | files/tests/task.rs::conflict_resolution_applies_to_all_and_duplicate_answers_are_refused; Apply-to-all only one prompt and both targets; grouped duplicate answer case. Rust evidence: pass. |
| `FilesTest.DuplicateConflictAnswerIsRefused` | grouped | Grouped Files fixture | files/tests/task.rs::conflict_resolution_applies_to_all_and_duplicate_answers_are_refused; Wrong/current/next-unannounced IDs denied, first accepted at most once, actual second decision independent. Rust evidence: pass. |
| `FilesTest.PasteIntoOwnFolderDuplicatesWithoutAsking` | direct | Direct Files fixture | files/tests/task.rs::paste_into_own_folder_duplicates_without_asking; Self-paste copies to numbered name with no prompts. Rust evidence: pass. |
| `FilesTest.AsynchronousConflictAndCancel` | direct | Direct Files fixture | files/tests/task.rs::asynchronous_conflict_and_cancel; KeepBoth completion; cancel while waiting does not overwrite destination. Rust evidence: pass. |
| `FilesTest.AdministratorFolderAsksBeforeTheHelper` | grouped | Grouped Files fixture | files/tests/task.rs::administrator_folder_asks_before_any_helper_call; files/tests/applications_folder.rs::administrator_folder_asks_before_the_helper; Nonroot temp folder; incorrect ID and conflict answer denied, rejected authorization cancels before helper; separate fake helper consent test. Rust evidence: pass. |
| `FilesTest.ControllerTrashUndo` | grouped | Grouped Files fixture | files/tests/task.rs::controller_trash_undo_and_redo; Undo returns trash item and updates history. Rust evidence: pass. |
| `FilesTest.ControllerTrashRedo` | grouped | Grouped Files fixture | files/tests/task.rs::controller_trash_undo_and_redo; Redo re-trashes item; new operation clears redo. Rust evidence: pass. |
| `FilesTest.ControllerCopyUndo` | direct | Direct Files fixture | files/tests/task.rs::controller_copy_undo; Undo trashes copy only; original preserved and redo restores copy. Rust evidence: pass. |
| `FilesTest.ControllerMergeHasNoUndo` | direct | Direct Files fixture | files/tests/task.rs::controller_merge_has_no_undo; Merge flag, both contents remain, undo unavailable. Rust evidence: pass. |
| `FilesTest.ControllerMoveUndo` | direct | Direct Files fixture | files/tests/task.rs::controller_move_undo_uses_actual_kept_name_and_per_file_targets; Undo uses actual numbered kept file and different origins; redo uses kept name. Rust evidence: pass. |
| `FilesTest.ControllerRenameAndMkdirUndo` | direct | Direct Files fixture | files/tests/task.rs::controller_rename_mkdir_undo_redo; Mkdir/rename undo-redo history both directions. Rust evidence: pass. |
| `FilesTest.ControllerFailedUndoIsDropped` | grouped | Grouped Files fixture | files/tests/task.rs::controller_failed_undo_dropped_and_empty_trash_forgets_restores; Failed rename undo ENOENT leaves no bogus history. Rust evidence: pass. |
| `FilesTest.ControllerEmptyTrashForgetsRestores` | direct | Direct Files fixture | files/tests/upstream_contract.rs::empty_trash_forgets_restore_but_keeps_earlier_unrelated_undo; Earlier unrelated rename history survives EmptyTrash, undo restores rename; discarded trash restore history unavailable. Rust evidence: pass. |
| `FilesTest.CrossDeviceMove` | grouped | Grouped Files fixture | files/tests/task.rs::cross_device_move_without_mounting_anything; files/tests/fileops.rs::cross_device_move_and_changed_source_is_preserved; Observed actual different temp filesystem and cancellation, preserved symlink; added concurrent source mutation regression. No mount creation. Rust evidence: pass. |
| `FilesTest.ProgressIncludesTotalsAndCurrentPath` | direct | Direct Files fixture | files/tests/task.rs::progress_includes_totals_current_path_and_origin_loop; Checks total bytes/items, progress monotonically increases, initial current path, dispatch on owner thread. Rust evidence: pass. |
| `FilesTest.CopyThatCannotFitFailsBeforeWriting` | direct | Direct Files fixture | files/src/task.rs::parity_tests::copy_that_cannot_fit_fails_before_writing_but_sparse_fits; Injected target capacity in execute path: full file ENOSPC before writing, sparse fixture succeeds; no disk fill/real capacity integration. Rust evidence: pass. |
| `FilesTest.PreparationSharesCancellation` | direct | Direct Files fixture | files/tests/task.rs::preparation_shares_cancellation; Shared atomic cancel across scan callback; scan aborts before mutation. Rust evidence: pass. |
| `FilesTest.TaskDestructionWhileWaiting` | grouped | Grouped Files fixture | files/tests/task.rs::task_destruction_waiting_and_cancel_before_mutation; Dropping task waiting for rename conflict retains both files; pre-cancelled Task case shared. Rust evidence: pass. |
| `FilesTest.AsynchronousErrorsAndMkdir` | grouped | Grouped Files fixture | files/tests/task.rs::asynchronous_errors_mkdir_and_link_drop; files/tests/task.rs::task_destruction_waiting_and_cancel_before_mutation; Mkdir success, unsupported URL ENOTSUP, pre-canceled mkdir leaves no path. Rust evidence: pass. |
| `FilesTest.LinkDrop` | grouped | Grouped Files fixture | files/tests/task.rs::asynchronous_errors_mkdir_and_link_drop; Drop action Link creates pointing symlink and preserves source. Rust evidence: pass. |
| `FilesTest.LinkDoesNotReplaceWhatItPointsTo` | direct | Direct Files fixture | files/tests/task.rs::link_does_not_replace_what_it_points_to; Aliased target replacement refused EINVAL, content retained, not symlink. Rust evidence: pass. |
| `FilesTest.TypeDescriptionsAndIcons` | direct | Direct Files fixture | files/tests/mime_regressions.rs::upstream_type_descriptions_and_icons; Upstream English comments, text/file/folder/home icons, alias and inheritance, actual host locale path. Rust evidence: pass. |

### `files/tests/mime_sniffer_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `MimeSnifferTest.LocalDirectoryDeletesSystemGlobs` | partial | Partial Files fixture | files/tests/mime_regressions.rs::upstream_local_directory_adds_globs_and_magic; files/tests/mime_regressions.rs::upstream_local_directory_deletes_system_globs; files/tests/mime_contract.rs::user_directory_deletes_system_globs; 7 of 11 original MIME override samples match on pinned Toolkit; exact deleted-glob branch separately ignored by default and explicitly rerun failing: Makefile, GNUmakefile, function.m, libsample.so.6 differ due to __NOGLOBS__/remaining globs. Logs mime-regressions and mime-regressions-blocked. Do not count exact original case passed. Across both MIME rows, three exact ignored regressions were explicitly run: 0 passed / 3 failed (mime-regressions-blocked.log). Rust evidence: mixed. |

### `files/tests/thumbnailers_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `ThumbnailersTest.RunsInstalledThumbnailer` | partial | Partial Files fixture | files/tests/thumbnails.rs::installed_thumbnailer_args_size_uri_and_unpublished_output; Handler descriptor tokens, dimensions and pixels validated; external positive cache publication/hit blocked by Toolkit API. Rust evidence: pass. |
| `ThumbnailersTest.ApplicationBundlesGoToTheirThumbnailer` | partial | Partial Files fixture | files/tests/thumbnails.rs::bundles_route_to_their_handler_not_ordinary_directories; Bundle handler routing and ordinary folder exclusion; external cache publication unavailable. Rust evidence: pass. |
| `ThumbnailersTest.ImagesStayInProcess` | direct | Direct Files fixture | files/tests/thumbnails.rs::images_stay_in_process_use_toolkit_cache; Toolkit image decoding and native normal cache entry without launching external handler. Rust evidence: pass. |
| `ThumbnailersTest.MediaGoStraightToTheThumbnailer` | direct | Direct Files fixture | files/tests/thumbnails.rs::media_go_straight_to_handler; PDF/video extension routes to registered handler before native decode. Rust evidence: pass. |
| `ThumbnailersTest.FontsGetAPageWithTheirLetters` | partial | Partial Files fixture | files/tests/thumbnails.rs::fonts_get_a_page_with_their_real_letters_without_a_display; files/tests/thumbnails.rs::script_only_face_is_not_substituted_by_the_pinned_gpui_backend; Opt-in font-previews uses genuine GPUI Fast/Lawn Toolkit Latin glyph mask, bounds and centered scaled page without a display. Pinned-font run 12/12, including real PDF. Arabic-only Noto face explicitly rejected rather than substituted; no external cache publication. Original full font-script and cache contract remains partial. Rust evidence: pass. |
| `ThumbnailersTest.CachedThumbnailsAreReadWithoutGenerating` | partial | Partial Files fixture | files/tests/thumbnails.rs::images_stay_in_process_use_toolkit_cache; Native generated cache and existence check; pinned Toolkit has no validating cache-only lookup, cannot prove non-generating read. Rust evidence: pass. |
| `ThumbnailersTest.TruncatedCacheEntryIsNotServed` | blocked | Blocked Files fixture | -; No Toolkit public non-generating validation/read API; behavior cannot be ported without changing Toolkit contract. Rust evidence: unrun. |
| `ThumbnailersTest.FailureIsRemembered` | blocked | Blocked Files fixture | files/tests/thumbnails.rs::no_false_marker_for_failed_external_generator; Related regression passes: external failures do not write false native marker; cannot publish correct fail or success cache through pinned toolkit. Rust evidence: pass. |
| `ThumbnailersTest.HangingThumbnailerIsStopped` | direct | Direct Files fixture | files/tests/thumbnails.rs::hanging_handler_is_stopped_as_a_group; Real isolated dummy external process 10s deadline and process-group cleanup. Rust evidence: pass. |
| `ThumbnailersTest.SkipsMissingPrograms` | direct | Direct Files fixture | files/tests/thumbnails.rs::unsupported_handler_skips_missing_tryexec; Missing handler executable / TryExec skipped. Rust evidence: pass. |
| `ThumbnailersTest.PicksUpNewThumbnailers` | direct | Direct Files fixture | files/tests/thumbnails.rs::picks_up_new_handlers; Handler installed in isolated descriptor directory picked up after refresh. Rust evidence: pass. |

### `files/tests/volume_manager_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `VolumeManagerTest.LifecycleAndOperations` | direct | Direct Files fixture | files/tests/volumes.rs::lifecycle_and_operations; files/tests/volumes.rs::stale_unmount_does_not_continue_after_owner_transition; Mock wire lifecycle, auth bit, owner transitions, mount/unmount/eject/power-off sequence, busy exclusion, errors. Peer owner transition mocked; no physical disk. Rust evidence: pass. |
| `VolumeManagerTest.EncryptedVolumeUnlocksMountsAndLocks` | direct | Direct Files fixture | files/tests/volumes.rs::encrypted_volume_unlocks_mounts_and_locks; Cleartext maps to encrypted block; wrong passphrase, unlock+mount, unmount+lock, eject; peer fake only. Rust evidence: pass. |
| `VolumeManagerTest.SystemMountPointsAreLeftOut` | direct | Direct Files fixture | files/tests/volumes.rs::system_mount_points_are_left_out; Synthetic mount points include root and allowed /mnt/media, hide system mounts; updates from signal. Rust evidence: pass. |

### `pdf/tests/pdf_test.cpp`

| Original case | Class | Status | Rust test / evidence |
|---|---|---|---|
| `PdfTest.PagesHaveTheirCountAndShownSize` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::pages_have_their_count_and_shown_size; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.ThumbnailUsesOnlyTheFirstPageAndHonorsRotation` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::thumbnail_first_page_honors_rotation; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.PagesRenderAtAScaleAndInParts` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::pages_render_at_scale_and_in_parts; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.TextHasItsCharactersAndBoxes` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::text_has_characters_and_boxes; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.LinksGoToAPageOrAnAddress` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::links_to_page_or_address; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.TheOutlineIsATree` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::outline_is_a_tree; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.StandardFontsDrawWhateverFontsTheSystemHas` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::standard_fonts_draw; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.TurnedAndCroppedPagesShowTheirPositions` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::turned_and_cropped_positions; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.APasswordIsAskedForAndChecked` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::password_requested_and_checked; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.DamagedAndMissingFilesAreUnreadable` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::damaged_and_missing_files_are_unreadable; genuine 8158 runtime; see pdf/PORT.md. |
| `PdfTest.CallsFromSeveralThreadsTakeTurns` | direct | Pinned native PDFium fixture | pdf/tests/document.rs::calls_from_several_threads_take_turns; genuine 8158 runtime; see pdf/PORT.md. |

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
* `files/CMakeLists.txt`: Build/fixture mapping. Rust lawn-files crate and workspace; not C++ ABI/library packaging.
* `files/CutefishFilesConfig.cmake.in`: Build/fixture mapping. Cargo workspace, no CMake config or binary compatibility.
* `files/tests/CMakeLists.txt`: Build/fixture mapping. Cargo regression targets listed under files/tests; 91 original cases mapped individually.
* `files/tests/testing.h`: Not verified. No packaging/fixture parity recorded.
* `pdf/CMakeLists.txt`: Build/fixture mapping. Rust crate and pdf/native/CMakeLists.txt; original 433-unit native source inventory consumed, standalone library and CLI; different build targets.
* `pdf/CutefishPdfConfig.cmake.in`: Build/fixture mapping. Cargo crate instead of the C++ CMake config. Not a C++ binary-compatible replacement.
* `pdf/cutefish-pdf.map`: Build/fixture mapping. pdf/native exports 51 PDFium C symbols for Rust, not upstream C++ Cutefish symbol versions.
* `pdf/cutefish-pdf.thumbnailer.in`: Build/fixture mapping. pdf/lawn-pdf.thumbnailer, installed PATH executable; verified via real Files→CLI test.
* `pdf/pdfium-sources.cmake`: Build/fixture mapping. Native CMake consumes exact pinned upstream inventory with checksum; no independent PDF engine or alternate list.
* `pdf/tests/CMakeLists.txt`: Build/fixture mapping. cargo test -p lawn-framework-pdf with real pinned native library; see pdf/PORT.md.
* `pdf/tests/data/protected.pdf`: Build/fixture mapping. Byte-for-byte upstream fixture in pdf/tests/data/protected.pdf; attribution/checksums in its fixture notes.

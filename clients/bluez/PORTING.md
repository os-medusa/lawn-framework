# BlueZ

Source: `clients/bluez/{bluetooth_object,devices_model,manager}.{h,cpp}` at cutefish-framework 9c61873bfd63350b4d37955f367f7a102866e289 (Reion Wong, BSD-3-Clause).

The Rust API uses `Rc<Manager>`, stable `Rc<BluetoothObject>`, Lawn Toolkit signals and the caller's event loop. Construct with an injected connection (`Manager::new`); `Manager::shared` enables the system rfkill monitor and desktop notifications. Only successful user-initiated Pair may set Trusted; a successful Trusted write precedes Connect. Agent1 accepts method calls only from the current unique BlueZ owner and while explicitly enabled. Transport, standard properties, variant serialization, subscriptions, async scheduling and locale collation come from lawn-toolkit. Snapshot reads and background invalidation refreshes are owner/object/revision bounded.

### Upstream scenario crosswalk

The private fixtures use a dedicated `dbus-daemon` without activation directories, a real protocol-compatible BlueZ object tree, controlled method/property replies, and no physical Bluetooth adapter. These are Rust scenarios, not executions of C++ gtests.

| Original ManagerTest | Rust test |
|---|---|
| AvailabilityDoesNotDependOnPower | availability_power_restart |
| PropertiesAndHotplug | properties_and_hotplug |
| RemovedChildObjectIsDropped | device_information_and_removed_child |
| ModelKeepsOrder / ModelFilters | model_filters_order_multiple_adapters |
| DiscoveryOwnership / FailedDiscoveryCanBeRetried | discovery_ownership_retry |
| PairTrustConnectForget / PairThroughDefaultAgent | pair_default_trust_connect_forget |
| DeviceInformation | device_information_and_removed_child |
| DisplayedCodeClosesWhenPaired | prompt_confirmation_validation_concurrent_cancel |
| FailedPairDoesNotTrust | failed_pair_does_not_trust |
| ConnectFailureIsExplained | connect_failure_explained |
| DismissedPairingIsQuiet | dismissed_pairing_is_quiet |
| ConfirmationAndValidation / CancellationAndConcurrentRequests | prompt_confirmation_validation_concurrent_cancel, pincode_validation_and_rejected_authorization |
| RestartAndPendingOperation | restart_ignores_old_pair_completion |
| ClosingPageCancelsPendingPair | closing_page_cancels_pending_pair |
| RejectForeignAgentCaller | agent_rejects_foreign_sender |
| SnapshotPreservesConcurrentEvents | snapshot_preserves_concurrent_events |
| InvalidatedPropertiesDoNotOverwriteNewSignals | invalidated_properties_do_not_overwrite_new_signals |
| RefreshOfRemovedObjectIsNotAnError | removed_object_refresh_is_quiet |
| MultipleAdapters | model_filters_order_multiple_adapters |

Additional fixture: `rfkill_abi_fixture` (kernel event bytes only). Coverage is scenario-level, not assertion-by-assertion equivalence: current fixtures do not drive physical pairing or radio switches, the notification service on a real desktop, every media/profile method, multiple devices' firmware strings, or operations on a physical second adapter.

Private transport: the default tests use a temporary dbus-daemon (never the system bus). With Unix listen disabled, run `LAWN_TEST_PEER=1 cargo test -p lawn-clients bluez` on a zbus in-memory P2P channel. In peer mode owner changes are authored by the fixture; bus-daemon routing and physical radios are not exercised.

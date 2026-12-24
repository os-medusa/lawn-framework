# Ten-client checkpoint validation

Rust 1.100.1, Linux x86_64. Both groups used LAWN_TEST_PEER=1, a real pinned Toolkit and the release-specific Cargo target. Names below are extracted from successful Cargo test output. The native-feature library run overlaps the default run: do not add the counts.

### Default locked workspace: 90 passed

```text
test accounts::account_picture::tests::presets ... ok
test audio::tests::defaults_and_streams_are_directional ... ok
test audio::model::tests::hotplug_defaults_external_data_and_reused_id_notify ... ok
test audio::model::tests::discovery_and_models_filter_by_class_and_sort_initial_rows ... ok
test audio::tests::filters_internal_and_dummy ... ok
test bluez::rfkill::rfkill_abi_fixture ... ok
test audio::tests::peak_meter_decay_and_invalid_numbers ... ok
test audio::tests::scale_and_balance ... ok
test bluez::tests::availability_power_restart ... ok
test bluez::tests::closing_page_cancels_pending_pair ... ok
test bluez::tests::device_information_and_removed_child ... ok
test bluez::tests::discovery_ownership_retry ... ok
test bluez::tests::dismissed_pairing_is_quiet ... ok
test bluez::tests::properties_and_hotplug ... ok
test bluez::tests::invalidated_properties_do_not_overwrite_new_signals ... ok
test bluez::tests::agent_rejects_foreign_sender ... ok
test bluez::tests::failed_pair_does_not_trust ... ok
test display::tests::draft_preserves_rows_unedited_placement_and_rejects_last_disable ... ok
test bluez::tests::model_filters_order_multiple_adapters ... ok
test display::tests::get_state_accepts_separate_top_level_cpp_arguments ... ok
test display::tests::each_concurrent_request_gets_its_own_result ... ok
test display::tests::losing_service_fails_pending_request ... ok
test display::tests::later_verdict_is_not_the_acceptance_reply ... ok
test display::tests::mirrors_and_placement_use_primary_and_edges ... ok
test display::tests::mode_change_keeps_nearest_refresh_rate ... ok
test display::tests::output_tests::external_state_does_not_become_an_edit ... ok
test display::tests::output_tests::mirroring_primary_needs_an_extended_source ... ok
test display::tests::output_tests::mirroring_mirror_source_moves_its_mirrors ... ok
test display::tests::output_tests::only_mode_changes_need_confirmation ... ok
test display::tests::output_tests::recommendations_follow_the_compositor ... ok
test display::tests::output_tests::mirroring_the_primary_hands_it_to_the_source ... ok
test display::tests::output_tests::rotations_map_both_ways ... ok
test display::tests::output_tests::screens_are_named_for_people ... ok
test display::tests::output_tests::selected_resolution_and_refresh_stay_consistent ... ok
test display::tests::output_tests::state_refresh_keeps_rows_and_layout ... ok
test display::tests::output_tests::switching_off_mirror_source_keeps_mirrors_on ... ok
test display::tests::private_bus_missing_service_never_returns_success ... ok
test display::tests::private_bus_roundtrips_state_and_configuration ... ok
test display::tests::sends_the_night_light ... ok
test display::types::tests::completion_generation_and_countdown ... ok
test display::types::tests::exact_versioned_signatures ... ok
test display::tests::private_bus_early_operation_and_unrelated_result ... ok
test bluez::tests::pair_default_trust_connect_forget ... ok
test bluez::tests::pincode_validation_and_rejected_authorization ... ok
test bluez::tests::prompt_confirmation_validation_concurrent_cancel ... ok
test bluez::tests::connect_failure_explained ... ok
test bluez::tests::removed_object_refresh_is_quiet ... ok
test bluez::tests::restart_ignores_old_pair_completion ... ok
test bluez::tests::snapshot_preserves_concurrent_events ... ok
test accounts_list_reuse_update_and_rollback ... ok
test appearance_snapshot_signal_and_no_signal_property ... ok
test no_device_or_service ... ok
test enrollment_progress_and_release ... ok
test reader_list_remove_errors_and_empty ... ok
test enrollment_errors_cancel_drop ... ok
test already_installed ... ok
test availability_follows_daemon ... ok
test cannot_cancel_password_prompt ... ok
test creation_reply_stays_pinned_across_owner_replacement ... ok
test failed_package_fetch_is_error ... ok
test check_takes_over_background ... ok
test dismissed_prompt_preserves_updates ... ok
test checks_after_fetching_lists ... ok
test failed_background_check_changes_nothing ... ok
test dismissed_or_stopped_install_returns_idle ... ok
test failed_refresh_is_error ... ok
test installs_known_package ... ok
test installs_downloading_then_installing ... ok
test loads_without_fetching_lists ... ok
test native_arch_only ... ok
test legacy_package_signal ... ok
test follows_active_update ... ok
test owner_loss_after_method_acceptance_finishes_once ... ok
test fetches_once_for_unknown_name ... ok
test vanished_update_not_installed ... ok
test stopped_update_available_again ... ok
test unavailable_then_retried ... ok
test no_bus_does_not_retain_callbacks ... ok
test reads_the_profiles ... ok
test reads_at_once_and_follows_changes ... ok
test sets_the_timezone ... ok
test setter_reports_errors_even_without_completion ... ok
test follows_the_daemon ... ok
test a_chosen_profile_shows_at_once ... ok
test a_refused_profile_goes_back ... ok
test login_and_absent_and_shared ... ok
test device_threshold_and_history ... ok
test powered_session_follows_services ... ok
test binds_lazily_without_switching_the_application_domain ... ok
test reads_original_russian_catalog ... ok
```

### Native-feature client library: 54 passed, 1 ignored

The opt-in test needs a socket-capable private PipeWire daemon. The sandbox cannot run it. The tests do not touch physical hardware.

```text
test audio::model::tests::hotplug_defaults_external_data_and_reused_id_notify ... ok
test audio::model::tests::discovery_and_models_filter_by_class_and_sort_initial_rows ... ok
test audio::native::last_shared_session_releases_and_comes_back_without_connecting ... ok
test audio::native::private_daemon_virtual_sink ... ignored, use clients/audio/test-private.sh to create a private null sink
test accounts::account_picture::tests::presets ... ok
test audio::params::profile_choice_is_deduplicated_and_availability_preserved ... ok
test audio::tests::filters_internal_and_dummy ... ok
test audio::native::parse_properties_from_real_spa_pod_bytes ... ok
test audio::native::tests::spa_per_channel_precedes_scalar_in_both_orders ... ok
test audio::tests::peak_meter_decay_and_invalid_numbers ... ok
test audio::tests::scale_and_balance ... ok
test audio::tests::defaults_and_streams_are_directional ... ok
test bluez::rfkill::rfkill_abi_fixture ... ok
test audio::params::tests::card_routes_are_filtered_and_profile_change_invalidates_active_route ... ok
test bluez::tests::availability_power_restart ... ok
test bluez::tests::device_information_and_removed_child ... ok
test bluez::tests::closing_page_cancels_pending_pair ... ok
test bluez::tests::connect_failure_explained ... ok
test bluez::tests::agent_rejects_foreign_sender ... ok
test bluez::tests::discovery_ownership_retry ... ok
test bluez::tests::removed_object_refresh_is_quiet ... ok
test bluez::tests::restart_ignores_old_pair_completion ... ok
test bluez::tests::snapshot_preserves_concurrent_events ... ok
test display::tests::draft_preserves_rows_unedited_placement_and_rejects_last_disable ... ok
test display::tests::each_concurrent_request_gets_its_own_result ... ok
test display::tests::get_state_accepts_separate_top_level_cpp_arguments ... ok
test bluez::tests::model_filters_order_multiple_adapters ... ok
test bluez::tests::pair_default_trust_connect_forget ... ok
test display::tests::later_verdict_is_not_the_acceptance_reply ... ok
test display::tests::losing_service_fails_pending_request ... ok
test display::tests::output_tests::external_state_does_not_become_an_edit ... ok
test display::tests::output_tests::mirroring_mirror_source_moves_its_mirrors ... ok
test display::tests::output_tests::mirroring_primary_needs_an_extended_source ... ok
test display::tests::output_tests::mirroring_the_primary_hands_it_to_the_source ... ok
test display::tests::output_tests::only_mode_changes_need_confirmation ... ok
test display::tests::mode_change_keeps_nearest_refresh_rate ... ok
test display::tests::mirrors_and_placement_use_primary_and_edges ... ok
test display::tests::output_tests::recommendations_follow_the_compositor ... ok
test display::tests::output_tests::selected_resolution_and_refresh_stay_consistent ... ok
test display::tests::output_tests::rotations_map_both_ways ... ok
test display::tests::output_tests::screens_are_named_for_people ... ok
test display::tests::output_tests::switching_off_mirror_source_keeps_mirrors_on ... ok
test display::tests::output_tests::state_refresh_keeps_rows_and_layout ... ok
test display::tests::private_bus_missing_service_never_returns_success ... ok
test display::tests::sends_the_night_light ... ok
test display::types::tests::completion_generation_and_countdown ... ok
test display::tests::private_bus_early_operation_and_unrelated_result ... ok
test display::types::tests::exact_versioned_signatures ... ok
test display::tests::private_bus_roundtrips_state_and_configuration ... ok
test bluez::tests::pincode_validation_and_rejected_authorization ... ok
test bluez::tests::prompt_confirmation_validation_concurrent_cancel ... ok
test bluez::tests::properties_and_hotplug ... ok
test bluez::tests::dismissed_pairing_is_quiet ... ok
test bluez::tests::failed_pair_does_not_trust ... ok
test bluez::tests::invalidated_properties_do_not_overwrite_new_signals ... ok
```

The corrected BlueZ fixture pre-registers the server interfaces before publishing connections. The same 18 cases passed three parallel repeats and one serial repeat in this release target.

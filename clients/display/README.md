# Display clients

`DisplayClient::new(connection, name)` accepts an explicit Lawn Toolkit D-Bus connection for embedded clients and deterministic tests. `session()` selects the Lawn service, `ru.medusium.lawn.DisplayConfig`, at `/ru/medusium/lawn/DisplayConfig` with interface `ru.medusium.lawn.DisplayConfig1`. A caller can supply an exact unique owner instead of the well-known name; the client does not fall back to Cutefish.

GetState preserves separate top-level D-Bus arguments and the field order of nested display/mode/placement structs. Configuration requests use the supplied instance, topology generation and applied revision. The Rust async API returns the compositor's **OperationFinished**, not its acceptance token. It subscribes before sending, pins the unique owner, rejects a lost owner, correlates tokens and waits until a returned state reflects the completion's revision. Power and lid requests share correlation but don't require a state snapshot. A non-success Operation is a completed rejection, not a transport error. Use `confirm_with_result` and `revert_with_result` to await the preview persistence or restoration verdict. Their `Operation` token differs from the preview token supplied by state; an explicit successful revert can carry the Cancelled code. The unit-returning wrappers acknowledge the same verdict and report rejection or degraded completion as an error.

`OutputModel` exposes stable-ID drafts, resolution/refresh choices, scales, mirror groups and edge-based placement. `Screen::edit` applies a change and requests a preview for an active-mode change. The UI drives refreshes from `changes()` and displays `State::confirmation_seconds(now_epoch_ms)`; it can call keep/revert without computing a compositor deadline itself. This is not a GUI or a compositor implementation.

`NightLight` wraps the separate services-daemon interface `org.cutefish.Services.NightLight`. Read current properties, subscribe to its native change stream and use its setters. Unlike C++, no speculative local “setter succeeded” property value is published.

For the native compositor use `display::night_light::NightLightClient`. This
uses the existing DisplayConfig1 owner, and separate
`GetNightLightState` / `SetNightLightConfiguration` / `NightLightChanged`
wire members. The compositor owns persistence, local-time scheduling, preview
and session admission, and the one native transform path. The client validates
temperature (2500–6500 K in 100 K steps), named schedule modes (Manual or
Custom) and distinct minute-of-day start/end values (including overnight
intervals). Do not use the old fire-and-forget tint setter or fall back to the
legacy daemon for native settings. A submitted policy is reported as applied
only after reading the exact accepted configuration and revision from the same
live owner. Enabled policy, currently active intent and requested output
counts are separate from physical presentation; timeout/conflict is an
unconfirmed result, not proof that the display remained unchanged. The signal
is advisory invalidation and can carry an unchanged configuration revision.

Tests cover signature/tuple fidelity, drafts, duplicate resolutions with different refresh rates, mirror switching, placement, preview and power/lid completion. With a session daemon available the service fixture uses a private bus; on socket-restricted hosts `LAWN_TEST_PEER=1` selects in-memory zbus channels. Neither path opens the real session service or monitors.

## Upstream regression scenarios

The six DisplayClientTest cases map to these Rust protocol fixtures:

| C++ scenario | Rust case |
|---|---|
| `RequestsNeedTheService` | `private_bus_missing_service_never_returns_success` |
| `SendsTheNightLight` | `sends_the_night_light (exact NoReplyExpected flag)` |
| `CompletesWhenTheOperationFinishesAfterTheReply` | `later_verdict_is_not_the_acceptance_reply` |
| `CompletesWhenARejectionArrivesBeforeTheReply` | `private_bus_early_operation_and_unrelated_result` |
| `EachRequestGetsItsOwnResult` | `each_concurrent_request_gets_its_own_result` |
| `LosingTheServiceFailsWhatIsPending` | `losing_service_fails_pending_request` |

All eleven OutputModelTest cases have separate counterparts in [output_tests.rs](output_tests.rs):

| C++ scenario | Rust case |
|---|---|
| `StateRefreshKeepsRowsAndLayout` | `state_refresh_keeps_rows_and_layout` |
| `OnlyModeChangesNeedConfirmation` | `only_mode_changes_need_confirmation` |
| `MirroringThePrimaryHandsItToTheSource` | `mirroring_the_primary_hands_it_to_the_source` |
| `MirroringThePrimaryNeedsAnExtendedSource` | `mirroring_primary_needs_an_extended_source` |
| `SwitchingOffAMirrorSourceKeepsItsMirrorsOn` | `switching_off_mirror_source_keeps_mirrors_on` |
| `MirroringAMirrorSourceMovesItsMirrors` | `mirroring_mirror_source_moves_its_mirrors` |
| `SelectedResolutionAndRefreshStayConsistent` | `selected_resolution_and_refresh_stay_consistent` |
| `ExternalStateDoesNotBecomeAnEdit` | `external_state_does_not_become_an_edit` |
| `RecommendationsFollowTheCompositor` | `recommendations_follow_the_compositor` |
| `ScreensAreNamedForPeople` | `screens_are_named_for_people` |
| `RotationsMapBothWays` | `rotations_map_both_ways` |

These verify state and externally visible requests, not C++ signal delivery counts. The in-memory owner-loss test injects the DBus owner-change protocol event; the private-daemon variant actually releases the name. Physical display and compositor timing remain out of scope of the fixtures.

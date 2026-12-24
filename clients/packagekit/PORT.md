# PackageKit verification
Source: Cutefish Framework `9c61873bfd63350b4d37955f367f7a102866e289`, `clients/packagekit`. This Rust module uses the toolkit's **real** Connection, Proxy, MatchRule, Slot, EventLoop and Signal types; it has no separate transport or event loop. The installer accepts both Debian (`amd64`, `arm64`, `all`) and Arch/Medusa (`x86_64`, `aarch64`, `any`) architecture spellings.

## Run
```sh
cargo test -p lawn-clients --test packagekit
# Environments forbidding even a private UNIX socket:
LAWN_TEST_PEER=1 cargo test -p lawn-clients --test packagekit
```
The default harness launches its own no-activation dbus-daemon, never the system bus. The cloud denies socket creation, so its verified run used two zbus endpoints on a private Channel and a minimal test name directory. That covers wire signatures, per-message authorization flags, property/signal ordering and asynchronous lifecycle. It does **not** validate a live PackageKit backend, actual package installation, polkit prompt, OS broker/activation, or distro packaging.

## Evidence
All 22 tests in `clients/tests/packagekit.rs` passed against Lawn Toolkit `05facb22b33c24c1bb4f5f166d25b420b448a989` using the second command above. The original C++ tests were ported, not executed as Rust binaries.

| Original C++ case | Rust integration test |
|---|---|
| `UpdatesTest.LoadsWithoutFetchingTheLists` | `loads_without_fetching_lists` |
| `UpdatesTest.ChecksAfterFetchingTheLists` | `checks_after_fetching_lists` |
| `UpdatesTest.AFailedRefreshIsAnError` | `failed_refresh_is_error` |
| `UpdatesTest.InstallsDownloadingThenInstalling` | `installs_downloading_then_installing` |
| `UpdatesTest.ADismissedPasswordPromptLeavesTheUpdatesAvailable` | `dismissed_prompt_preserves_updates` |
| `UpdatesTest.AStoppedUpdateIsAvailableAgain` | `stopped_update_available_again` |
| `UpdatesTest.FollowsAnUpdateAlreadyRunning` | `follows_active_update` |
| `UpdatesTest.AnUpdateGoneBeforeItIsFollowedIsNoInstall` | `vanished_update_not_installed` |
| `UpdatesTest.AFailedBackgroundCheckChangesNothing` | `failed_background_check_changes_nothing` |
| `UpdatesTest.ACheckTakesOverFromABackgroundOne` | `check_takes_over_background` |
| `InstallerTest.InstallsAPackageTheListsKnow` | `installs_known_package` |
| `InstallerTest.InstallsOnlyThePackageOfThisArchitecture` | `native_arch_only` |
| `InstallerTest.AnInstalledPackageIsInstalledAtOnce` | `already_installed` |
| `InstallerTest.FetchesTheListsOnceForAnUnknownName` | `fetches_once_for_unknown_name` |
| `InstallerTest.ANameNoSourceHasIsUnavailable` | `unavailable_then_retried` |
| `InstallerTest.AFailedFetchIsAnError` | `failed_package_fetch_is_error` |
| `InstallerTest.ADismissedPasswordPromptOrAStopIsIdleAgain` | `dismissed_or_stopped_install_returns_idle` |
| `InstallerTest.NothingStopsItWhileThePasswordIsAskedFor` | `cannot_cancel_password_prompt` |
| `UpdatesTest.AvailabilityFollowsTheDaemon` | `availability_follows_daemon` |
| Additional: PackageKit pre-1.3 single `Package` signal | `legacy_package_signal` |
| Additional: daemon replaced after creation reply, before UI callback | `creation_reply_stays_pinned_across_owner_replacement` |
| Additional: loss after method acceptance finishes only once | `owner_loss_after_method_acceptance_finishes_once` |

Creation and discovery pin the authenticated sender returned by the same D-Bus message as the object path. The transaction matches owner loss before verifying current ownership; hints, operations and cancellation never switch to a replacement service using the same path.

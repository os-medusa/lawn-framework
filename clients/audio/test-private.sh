#!/bin/sh
# SPDX-License-Identifier: BSD-3-Clause
# Run in the repo's root. No host audio socket or session service is used.
set -eu
fixtures=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
runtime=$(mktemp -d)
daemon=''
trap 'if [ -n "$daemon" ]; then kill "$daemon" 2>/dev/null || :; wait "$daemon" 2>/dev/null || :; fi; rm -rf -- "$runtime"' EXIT
# Isolate the daemon itself as well as the client.
export XDG_RUNTIME_DIR="$runtime" PIPEWIRE_RUNTIME_DIR="$runtime" PIPEWIRE_REMOTE=lawn-private-audio-test
export LAWN_TEST_PIPEWIRE_RUNTIME="$runtime"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export XDG_CONFIG_HOME="$runtime/config" HOME="$runtime/home"
export DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/no-bus"
mkdir -p "$HOME" "$XDG_CONFIG_HOME"
pipewire -c "$fixtures/private-pipewire.conf" >"$runtime/daemon.log" 2>&1 &
daemon=$!
i=0
while [ ! -S "$runtime/$PIPEWIRE_REMOTE" ]; do
    if ! kill -0 "$daemon" 2>/dev/null || [ "$i" -ge 100 ]; then cat "$runtime/daemon.log" >&2; exit 1; fi
    i=$((i+1)); sleep 0.05
done
if [ "$#" -gt 0 ]; then "$@"; else cargo test -p lawn-clients --features native-audio --lib private_daemon_virtual_sink -- --ignored; fi

# Lawn service clients

No session is started by importing the crate. Services and buses are explicit constructor dependencies. The default system/session convenience constructors are for actual desktop applications; tests must inject their own connections.

The service clients built around Lawn’s local event loop return `Rc` handles. Keep the `EventLoop` alive and dispatch it on the constructing thread. Asynchronous D-Bus replies are delivered there; a dropped model does not receive late callbacks. `Signal::connect` returns a subscription that must be retained. Dropping it disconnects it. Method and signal names on the wire remain the original service names, not “Lawn” names.

```rust,no_run
use lawn_clients::timedate::TimeDate;
use lawn_toolkit::base::{dbus::Connection, event_loop::EventLoop};
let loop_ = EventLoop::new()?;
let clock = TimeDate::new(&loop_, Connection::system().ok());
if clock.is_available() {
    println!("{}", clock.timezone());
}
# Ok::<(), std::io::Error>(())
```

## Tests

`cargo test -p lawn-clients` exercises the aggregate crate. The D-Bus integration fixtures must not use the real desktop or system bus. The shared private-bus fixture starts its own `dbus-daemon` with no activation directories or helpers. On a host that forbids Unix socket listeners, `LAWN_TEST_PEER=1 cargo test -p lawn-clients --test time_power --test accounts --test appearance --test fprint --test upower` explicitly runs those single-server scenarios over in-memory zbus message channels. This is not a substitute for owner routing, restart, multi-client, physical devices, or policy authorization tests.

`--features native-audio` enables native PipeWire support. Tests should not apply real audio routing, start fingerprint enrollment against a real reader, change system power profiles, create users, or install packages.

## Source and wire contracts

The source owner and BSD-3-Clause SPDX identifiers are retained in ported modules. The toolkit provides its Linux event loop, signals, typed D-Bus transport, properties, settings, and variants; no second D-Bus client library or general settings layer is provided here. See the crate's module APIs for separate audio, BlueZ, display and NetworkManager facilities.

## External monitor brightness (Linux)

`brightness::ddc::DdcClient` is separate from the logind system backlight.
It uses the existing app connections, a current DisplayConfig1 physical output
and an ordinary user session. The optional runtime provider is the distribution's
**ddcutil 3.0.2** executable, not a linked library or a daemon. No sudo, helper
installation, device permission changes or X11 session are requested. A missing
helper, unsupported version, disabled monitor DDC/CI, missing device rights,
virtual/internal output, MST, ambiguous route or active legacy owner leaves the
control unavailable. No simulated/software brightness or alternative monitor.

Why a provider version check? In [its selector implementation](https://github.com/rockowitz/ddcutil/blob/v3.0.2/src/app_ddcutil/main.c),
bus **and** EDID enables discovery; bus alone loses the expected EDID check.
We exclude every other bus in this version's entire 8-bit bus namespace before
its [hardware scan](https://github.com/rockowitz/ddcutil/blob/v3.0.2/src/i2c/i2c_bus_collections.c),
disable USB, config, display cache and user-defined features, and request the
live EDID route. Kernel/udev enumeration is *not* a hardware read of each bus.
A new helper version needs its selection policy checked before enabling it.
The selected EDID is supplied to the local program; no driver text or hardware
serials are included in application errors.

`observe` reads [continuous VCP 10](https://www.ddcutil.com/command_getvcp/)
on demand; do not call it every render/timer tick. A write checks the exact
current selection, current hardware observation, owner, session and request
gate, issues one absolute value, then separately reads back VCP 10. Failure
after submission does not mean the value is unchanged: re-read, do not replay.
Neither independent buses nor re-reading kernel EDID makes hotplug atomic.
Real device behaviour must be checked on the user's monitor.

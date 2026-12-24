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

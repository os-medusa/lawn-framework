// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Native registry observation and node control. Call dispatch on the creating thread.
use super::{AudioObject, Kind, Properties, Registry, State, strict_id};
use pipewire as pw;
use pw::{
    permissions::PermissionFlags,
    properties::properties,
    spa::{
        self,
        param::{ParamInfoFlags, ParamType},
        pod::{
            Object, Pod, Property, Value, ValueArray, deserialize::PodDeserializer,
            serialize::PodSerializer,
        },
        sys,
    },
    types::ObjectType,
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io::{self, Cursor},
    os::fd::BorrowedFd,
    rc::Rc,
    time::Duration,
};

struct NodeBinding {
    _listener: pw::node::NodeListener,
    node: pw::node::Node,
}
struct DeviceBinding {
    _listener: pw::device::DeviceListener,
    device: pw::device::Device,
    writable: bool,
}
struct MetadataBinding {
    _listener: pw::metadata::MetadataListener,
    proxy: pw::metadata::Metadata,
    id: u32,
    writable: bool,
}
#[derive(Default)]
struct Bindings {
    devices: BTreeMap<u32, DeviceBinding>,
    nodes: BTreeMap<u32, NodeBinding>,
    metadata: Option<MetadataBinding>,
}
/// Holds listeners before their proxies, and proxies before the connection, for orderly teardown.
pub struct Backend {
    models: super::model::Models,
    _registry_listener: pw::registry::Listener,
    _core_listener: pw::core::Listener,
    bindings: Rc<RefCell<Bindings>>,
    registry: Rc<RefCell<Registry>>,
    error: Rc<RefCell<Option<io::Error>>>,
    _pw_registry: pw::registry::RegistryRc,
    _core: pw::core::CoreRc,
    _context: pw::context::ContextRc,
    loop_: pw::main_loop::MainLoopRc,
}
fn dict(p: &spa::utils::dict::DictRef) -> Properties {
    p.iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}
fn update_props(obj: &mut AudioObject, p: &Object) {
    if p.type_ != sys::SPA_TYPE_OBJECT_Props {
        return;
    }
    for prop in &p.properties {
        if let (sys::SPA_PROP_channelVolumes, Value::ValueArray(ValueArray::Float(v))) =
            (prop.key, &prop.value)
            && !v.is_empty()
        {
            obj.channel_volume = true;
            obj.volumes = v
                .iter()
                .take(64)
                .map(|v| if v.is_finite() { v.max(0.) } else { 0. })
                .collect();
        }
    }
    for prop in &p.properties {
        match (prop.key, &prop.value) {
            (sys::SPA_PROP_volume, Value::Float(v)) if !obj.channel_volume && v.is_finite() => {
                obj.volumes = vec![v.max(0.)]
            }
            (sys::SPA_PROP_mute, Value::Bool(v)) => obj.muted = *v,
            (sys::SPA_PROP_channelMap, Value::ValueArray(ValueArray::Id(ids))) => {
                obj.channel_positions = ids.iter().take(64).map(|v| v.0).collect()
            }
            _ => {}
        }
    }
}
impl Backend {
    pub(super) fn core(&self) -> &pw::core::Core {
        &self._core
    }
    /// A named remote is useful for sandboxes. Never silently fall back to another remote.
    pub fn connect(remote: Option<&str>) -> Result<Self, pw::Error> {
        pw::init();
        let loop_ = pw::main_loop::MainLoopRc::new(None)?;
        let context = pw::context::ContextRc::new(&loop_, None)?;
        let mut properties =
            properties! {"application.name"=>"Lawn Audio","application.id"=>"org.cutefish.Audio"};
        if let Some(remote) = remote {
            properties.insert("remote.name", remote);
        }
        let core = context.connect_rc(Some(properties))?;
        let pw_registry = core.get_registry_rc()?;
        let registry = Rc::new(RefCell::new(Registry::default()));
        let binds = Rc::new(RefCell::new(Bindings::default()));
        let model = registry.clone();
        let bindings = binds.clone();
        let weak = pw_registry.downgrade();
        let removed = registry.clone();
        let remove_bind = binds.clone();
        let listener = pw_registry
            .add_listener_local()
            .global(move |g| {
                let (Some(p), Some(reg)) = (g.props, weak.upgrade()) else {
                    return;
                };
                let id = g.id;
                let writable = g.permissions.contains(PermissionFlags::W);
                if g.type_ == ObjectType::Link {
                    if let Some(pair) = p
                        .get("link.output.node")
                        .and_then(strict_id)
                        .zip(p.get("link.input.node").and_then(strict_id))
                    {
                        model.borrow_mut().links.insert(id, pair);
                    }
                    return;
                }
                if g.type_ == ObjectType::Metadata {
                    if p.get("metadata.name") != Some("default")
                        || bindings.borrow().metadata.is_some()
                    {
                        return;
                    }
                    let Ok(proxy) = reg.bind::<pw::metadata::Metadata, _>(g) else {
                        return;
                    };
                    let changes = model.clone();
                    let listener = proxy
                        .add_listener_local()
                        .property(move |subject, key, _ty, value| {
                            if subject == 0 {
                                let name = value
                                    .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                                    .and_then(|v| v.get("name")?.as_str().map(str::to_owned))
                                    .unwrap_or_default();
                                let mut r = changes.borrow_mut();
                                if key.is_none() || key == Some("default.audio.sink") {
                                    r.default_sink = name.clone()
                                }
                                if key.is_none() || key == Some("default.audio.source") {
                                    r.default_source = name
                                }
                            }
                            0
                        })
                        .register();
                    bindings.borrow_mut().metadata = Some(MetadataBinding {
                        _listener: listener,
                        proxy,
                        id,
                        writable,
                    });
                    return;
                }
                let intf = match g.type_ {
                    ObjectType::Node => "Node",
                    ObjectType::Device => "Device",
                    _ => return,
                };
                let Some(obj) = AudioObject::from_registry(id, intf, dict(p)) else {
                    return;
                };
                if obj.kind == Kind::Card {
                    let Ok(device) = reg.bind::<pw::device::Device, _>(g) else {
                        return;
                    };
                    model.borrow_mut().upsert(obj);
                    let changes = model.clone();
                    let properties = model.clone();
                    let listener = device
                        .add_listener_local()
                        .info(move |info| {
                            if let Some(o) = properties.borrow_mut().objects.get_mut(&id)
                                && let Some(p) = info.props()
                            {
                                o.properties.extend(dict(p))
                            }
                        })
                        .param(move |_, ty, slot, _, pod| {
                            let mut r = changes.borrow_mut();
                            if let Some(pod) = pod
                                && let Ok((_, Value::Object(p))) =
                                    PodDeserializer::deserialize_any_from(pod.as_bytes())
                                && let Some((dev, props)) =
                                    super::params::route_param(&mut r, id, ty, slot, &p)
                            {
                                for n in r.objects.values_mut().filter(|o| {
                                    o.kind != Kind::Card
                                        && o.card_index() == Some(id)
                                        && o.profile_device() == Some(dev)
                                }) {
                                    update_props(n, &props);
                                }
                            }
                        })
                        .register();
                    device.subscribe_params(&[
                        ParamType::EnumProfile,
                        ParamType::Profile,
                        ParamType::EnumRoute,
                        ParamType::Route,
                    ]);
                    bindings.borrow_mut().devices.insert(
                        id,
                        DeviceBinding {
                            _listener: listener,
                            device,
                            writable,
                        },
                    );
                    return;
                }
                let Ok(node) = reg.bind::<pw::node::Node, _>(g) else {
                    return;
                };
                model.borrow_mut().upsert(obj);
                let n = model.clone();
                let params = model.clone();
                let listener = node
                    .add_listener_local()
                    .info(move |info| {
                        if let Some(o) = n.borrow_mut().objects.get_mut(&id) {
                            if let Some(props) = info.props() {
                                o.properties.extend(dict(props));
                            }
                            if info.change_mask().contains(pw::node::NodeChangeMask::STATE) {
                                o.state = match info.state() {
                                    pw::node::NodeState::Running => State::Running,
                                    pw::node::NodeState::Idle => State::Idle,
                                    pw::node::NodeState::Suspended => State::Suspended,
                                    _ => State::Unknown,
                                }
                            }
                            if info
                                .change_mask()
                                .contains(pw::node::NodeChangeMask::PARAMS)
                            {
                                o.writable = writable
                                    && info.params().iter().any(|p| {
                                        p.id() == ParamType::Props
                                            && p.flags().contains(ParamInfoFlags::WRITE)
                                    });
                            }
                        }
                    })
                    .param(move |_, kind, _, _, p| {
                        if kind == ParamType::Props
                            && let Some(p) = p
                            && let Ok((_, Value::Object(v))) =
                                PodDeserializer::deserialize_any_from(p.as_bytes())
                            && let Some(o) = params.borrow_mut().objects.get_mut(&id)
                        {
                            update_props(o, &v)
                        }
                    })
                    .register();
                node.subscribe_params(&[ParamType::Props]);
                bindings.borrow_mut().nodes.insert(
                    id,
                    NodeBinding {
                        _listener: listener,
                        node,
                    },
                );
            })
            .global_remove(move |id| {
                let mut b = remove_bind.borrow_mut();
                let mut r = removed.borrow_mut();
                b.nodes.remove(&id);
                b.devices.remove(&id);
                r.cards.remove(&id);
                r.remove_object(id);
                r.links.remove(&id);
                if b.metadata.as_ref().is_some_and(|m| m.id == id) {
                    b.metadata.take();
                    r.default_sink.clear();
                    r.default_source.clear();
                }
            })
            .register();
        let error = Rc::new(RefCell::new(None));
        let on_err = error.clone();
        let core_listener = core
            .add_listener_local()
            .error(move |id, _, result, message| {
                let kind = if id == 0 && (result == -32 || result == -104) {
                    io::ErrorKind::ConnectionReset
                } else {
                    io::ErrorKind::Other
                };
                *on_err.borrow_mut() = Some(io::Error::new(kind, message.to_string()));
            })
            .register();
        Ok(Self {
            models: Default::default(),
            _registry_listener: listener,
            _core_listener: core_listener,
            bindings: binds,
            registry,
            error,
            _pw_registry: pw_registry,
            _core: core,
            _context: context,
            loop_,
        })
    }
    /// Borrow the native PipeWire loop descriptor for level-triggered readability.
    ///
    /// Watch it on the creating thread, then call `dispatch(Duration::ZERO)`
    /// when readable. Do not read or close the descriptor itself. If the
    /// host loop duplicates it, remove that watch before replacing this
    /// backend (or immediately after `Session::dispatch` disconnects).
    ///
    /// The descriptor cannot outlive the backend borrow:
    ///
    /// ```compile_fail
    /// use lawn_clients::audio::Backend;
    /// use std::os::fd::BorrowedFd;
    ///
    /// fn stale(backend: Backend) -> BorrowedFd<'static> {
    ///     backend.readiness_fd()
    /// }
    /// ```
    pub fn readiness_fd(&self) -> BorrowedFd<'_> {
        self.loop_.loop_().fd()
    }
    /// Dispatch the registry and parameter updates without holding any user callback or model borrow.
    pub fn dispatch(&self, timeout: Duration) -> io::Result<()> {
        let n = self.loop_.loop_().iterate(timeout);
        if !self.models.is_empty() {
            self.models.update(&self.snapshot());
        }
        if n < 0 {
            return Err(io::Error::from_raw_os_error(-n));
        }
        if let Some(e) = self.error.borrow_mut().take() {
            return Err(e);
        }
        Ok(())
    }
    pub fn model(&self, kind: Kind) -> Rc<super::AudioModel> {
        self.models.add(kind, &self.registry.borrow())
    }
    pub fn snapshot(&self) -> Registry {
        self.registry.borrow().clone()
    }
    fn set_param(&self, id: u32, property: Property) -> io::Result<()> {
        let r = self.registry.borrow();
        let obj = r.objects.get(&id).ok_or(io::ErrorKind::NotFound)?;
        if !obj.writable {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let pod_object = Object {
            type_: sys::SPA_TYPE_OBJECT_Props,
            id: ParamType::Props.as_raw(),
            properties: vec![property],
        };
        if let Some((card, dev, route)) = super::params::active_route(&r, obj)
            && r.cards
                .get(&card)
                .is_some_and(|c| c.route_with_props.contains(&dev))
        {
            return self.device_write(
                card,
                ParamType::Route,
                sys::SPA_TYPE_OBJECT_ParamRoute,
                vec![
                    Property::new(sys::SPA_PARAM_ROUTE_index, Value::Int(route)),
                    Property::new(sys::SPA_PARAM_ROUTE_device, Value::Int(dev)),
                    Property::new(sys::SPA_PARAM_ROUTE_props, Value::Object(pod_object)),
                    Property::new(sys::SPA_PARAM_ROUTE_save, Value::Bool(true)),
                ],
            );
        }
        let obj = Value::Object(pod_object);
        let bytes = PodSerializer::serialize(Cursor::new(Vec::new()), &obj)
            .map_err(io::Error::other)?
            .0
            .into_inner();
        let pod = Pod::from_bytes(&bytes).ok_or(io::ErrorKind::InvalidData)?;
        let b = self.bindings.borrow();
        b.nodes
            .get(&id)
            .ok_or(io::ErrorKind::NotFound)?
            .node
            .set_param(ParamType::Props, 0, pod);
        Ok(())
    }
    fn device_write(
        &self,
        id: u32,
        ty: ParamType,
        type_: u32,
        properties: Vec<Property>,
    ) -> io::Result<()> {
        let b = self.bindings.borrow();
        let d = b.devices.get(&id).ok_or(io::ErrorKind::NotFound)?;
        if !d.writable {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let obj = Value::Object(Object {
            type_,
            id: ty.as_raw(),
            properties,
        });
        let bytes = PodSerializer::serialize(Cursor::new(Vec::new()), &obj)
            .map_err(io::Error::other)?
            .0
            .into_inner();
        d.device.set_param(
            ty,
            0,
            Pod::from_bytes(&bytes).ok_or(io::ErrorKind::InvalidData)?,
        );
        Ok(())
    }
    pub fn set_profile(&self, card: u32, row: usize) -> io::Result<()> {
        let r = self.registry.borrow();
        let choice = r
            .cards
            .get(&card)
            .and_then(|c| c.profiles.get(row))
            .filter(|c| c.availability != super::Availability::Unavailable)
            .ok_or(io::ErrorKind::InvalidInput)?;
        self.device_write(
            card,
            ParamType::Profile,
            sys::SPA_TYPE_OBJECT_ParamProfile,
            vec![
                Property::new(sys::SPA_PARAM_PROFILE_index, Value::Int(choice.index)),
                Property::new(sys::SPA_PARAM_PROFILE_save, Value::Bool(true)),
            ],
        )
    }
    pub fn set_port(&self, id: u32, row: usize) -> io::Result<()> {
        let r = self.registry.borrow();
        let o = r.objects.get(&id).ok_or(io::ErrorKind::NotFound)?;
        let ports = r.ports(o);
        let choice = ports
            .get(row)
            .filter(|p| p.availability != super::Availability::Unavailable)
            .ok_or(io::ErrorKind::InvalidInput)?;
        let dev = o
            .profile_device()
            .filter(|d| *d >= 0)
            .ok_or(io::ErrorKind::InvalidInput)?;
        self.device_write(
            o.card_index().ok_or(io::ErrorKind::InvalidInput)?,
            ParamType::Route,
            sys::SPA_TYPE_OBJECT_ParamRoute,
            vec![
                Property::new(sys::SPA_PARAM_ROUTE_index, Value::Int(choice.index)),
                Property::new(sys::SPA_PARAM_ROUTE_device, Value::Int(dev)),
                Property::new(sys::SPA_PARAM_ROUTE_save, Value::Bool(true)),
            ],
        )
    }
    pub fn set_muted(&self, id: u32, mute: bool) -> io::Result<()> {
        self.set_param(id, Property::new(sys::SPA_PROP_mute, Value::Bool(mute)))
    }
    pub fn set_volume(&self, id: u32, volume: f64) -> io::Result<()> {
        let (channels, values) = {
            let r = self.registry.borrow();
            let obj = r.objects.get(&id).ok_or(io::ErrorKind::NotFound)?;
            if !obj.writable {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            (
                obj.channel_volume,
                obj.scaled_channels(volume)
                    .ok_or(io::ErrorKind::InvalidInput)?,
            )
        };
        self.set_param(
            id,
            if channels {
                Property::new(
                    sys::SPA_PROP_channelVolumes,
                    Value::ValueArray(ValueArray::Float(values)),
                )
            } else {
                Property::new(sys::SPA_PROP_volume, Value::Float(values[0]))
            },
        )
    }
    pub fn set_channel_volumes(&self, id: u32, channels: &[f64]) -> io::Result<()> {
        let per_channel = {
            let registry = self.registry.borrow();
            let o = registry.objects.get(&id).ok_or(io::ErrorKind::NotFound)?;
            if !o.writable {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            if channels.is_empty()
                || channels.len() != o.volumes.len()
                || channels.iter().any(|v| !v.is_finite())
            {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            o.channel_volume
        };
        let mut values = channels.iter().copied().map(super::to_linear);
        self.set_param(
            id,
            if per_channel {
                Property::new(
                    sys::SPA_PROP_channelVolumes,
                    Value::ValueArray(ValueArray::Float(values.collect())),
                )
            } else {
                Property::new(sys::SPA_PROP_volume, Value::Float(values.next().unwrap()))
            },
        )
    }
    pub fn set_channel_volume(&self, id: u32, channel: usize, value: f64) -> io::Result<()> {
        let mut v = self
            .registry
            .borrow()
            .objects
            .get(&id)
            .ok_or(io::ErrorKind::NotFound)?
            .channel_volumes();
        *v.get_mut(channel).ok_or(io::ErrorKind::InvalidInput)? = value;
        self.set_channel_volumes(id, &v)
    }
    pub fn switch_streams(&self, target: u32) -> io::Result<()> {
        let ids = {
            let r = self.registry.borrow();
            let k = match r.objects.get(&target).map(|o| o.kind) {
                Some(Kind::Sink) => Kind::Playback,
                Some(Kind::Source) => Kind::Capture,
                _ => return Err(io::ErrorKind::InvalidInput.into()),
            };
            r.by_kind(k).map(|o| o.id).collect::<Vec<_>>()
        };
        for id in ids {
            self.move_stream(id, target)?
        }
        Ok(())
    }
    pub fn set_default(&self, id: u32, enable: bool) -> io::Result<()> {
        let r = self.registry.borrow();
        let o = r.objects.get(&id).ok_or(io::ErrorKind::NotFound)?;
        let key = match o.kind {
            Kind::Sink => "default.configured.audio.sink",
            Kind::Source => "default.configured.audio.source",
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        if !enable && !r.default_node(o.kind).is_some_and(|d| d.id == id) {
            return Ok(());
        }
        let b = self.bindings.borrow();
        let m = b.metadata.as_ref().ok_or(io::ErrorKind::NotFound)?;
        if !m.writable {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let name = serde_json::json!({"name":o.name()}).to_string();
        m.proxy.set_property(
            0,
            key,
            Some("Spa:String:JSON"),
            enable.then_some(name.as_str()),
        );
        Ok(())
    }
    pub fn move_stream(&self, id: u32, target: u32) -> io::Result<()> {
        let r = self.registry.borrow();
        let o = r.objects.get(&id).ok_or(io::ErrorKind::NotFound)?;
        let t = r.objects.get(&target).ok_or(io::ErrorKind::NotFound)?;
        if !matches!(
            (o.kind, t.kind),
            (Kind::Playback, Kind::Sink) | (Kind::Capture, Kind::Source)
        ) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let serial = t.property("object.serial");
        if serial.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let b = self.bindings.borrow();
        let m = b.metadata.as_ref().ok_or(io::ErrorKind::NotFound)?;
        if !m.writable {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        m.proxy
            .set_property(id, "target.object", Some("Spa:Id"), Some(serial));
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_loop_readiness_drives_nonblocking_toolkit_dispatch() {
        use lawn_toolkit::base::event_loop::EventLoop;
        use std::cell::Cell;

        // Native SPA loop only: no context, daemon connection or hardware.
        let main = pw::main_loop::MainLoopRc::new(None).unwrap();
        let invoked = Rc::new(Cell::new(0));
        let calls = invoked.clone();
        let event = main.loop_().add_event(move || calls.set(calls.get() + 1));
        let host = EventLoop::new().unwrap();
        let iterations = Rc::new(Cell::new(0));
        let count = iterations.clone();
        let dispatch = main.clone();
        let watch = host
            .watch(main.loop_().fd(), libc::EPOLLIN as u32, move |_, _| {
                count.set(count.get() + 1);
                assert!(dispatch.loop_().iterate(Duration::ZERO) >= 0);
            })
            .unwrap();

        host.dispatch().unwrap();
        assert_eq!(iterations.get(), 0);
        event.signal().into_result().unwrap();
        host.dispatch().unwrap();
        assert_eq!(iterations.get(), 1);
        assert_eq!(invoked.get(), 1);
        host.dispatch().unwrap();
        assert_eq!(iterations.get(), 1); // readiness drained, not a busy loop

        host.unwatch(watch);
        event.signal().into_result().unwrap();
        host.dispatch().unwrap();
        assert_eq!(iterations.get(), 1); // no stale host callback
        assert!(main.loop_().iterate(Duration::ZERO) >= 0);
        assert_eq!(invoked.get(), 2); // unwatch did not close the loop's fd
    }

    #[test]
    fn disconnected_session_exposes_one_shot_retry_deadline() {
        use std::time::Instant;
        let before = Instant::now();
        let mut session = Session::new(Some("lawn-unused-test".into()));
        assert!(session.backend().is_none());
        let initial = session.retry_at().unwrap();
        assert!((before..=Instant::now()).contains(&initial));

        // Prove dispatch before the deadline does not attempt a connection.
        let future = Instant::now() + Duration::from_secs(60);
        session.retry_at = future;
        session.dispatch(Duration::ZERO).unwrap();
        assert_eq!(session.retry_at(), Some(future));
        assert!(session.backend().is_none());
    }

    #[test]
    fn spa_per_channel_precedes_scalar_in_both_orders() {
        let mut obj = AudioObject::from_registry(
            1,
            "Node",
            [("media.class".into(), "Audio/Sink".into())].into(),
        )
        .unwrap();
        for rev in [false, true] {
            let mut properties = vec![
                Property::new(sys::SPA_PROP_volume, Value::Float(4.)),
                Property::new(sys::SPA_PROP_mute, Value::Bool(true)),
                Property::new(
                    sys::SPA_PROP_channelVolumes,
                    Value::ValueArray(ValueArray::Float(vec![0.125, -1., f32::NAN])),
                ),
            ];
            if rev {
                properties.reverse()
            }
            let p = Object {
                type_: sys::SPA_TYPE_OBJECT_Props,
                id: ParamType::Props.as_raw(),
                properties,
            };
            update_props(&mut obj, &p);
            assert_eq!(obj.channel_volumes(), [0.5, 0., 0.]);
            assert!(obj.muted);
        }
    }
}
#[cfg(test)]
#[test]
#[ignore = "use clients/audio/test-private.sh to create a private null sink"]
fn private_daemon_virtual_sink() {
    use std::os::unix::fs::FileTypeExt;
    let dir = std::env::var_os("LAWN_TEST_PIPEWIRE_RUNTIME").expect("use the isolated test script");
    assert_eq!(
        Some(&dir),
        std::env::var_os("PIPEWIRE_RUNTIME_DIR").as_ref()
    );
    let name = "lawn-private-audio-test";
    assert!(
        std::fs::metadata(std::path::Path::new(&dir).join(name))
            .unwrap()
            .file_type()
            .is_socket()
    );
    // Wait on the public readiness descriptor, not a periodic dispatch.
    // A bounded wait is only a test watchdog for missing events.
    fn wait_readable(backend: &Backend, deadline: std::time::Instant) {
        use std::os::fd::AsRawFd;
        let fd = backend.readiness_fd();
        let mut ready = libc::pollfd {
            fd: fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!left.is_zero(), "PipeWire readiness timed out");
            let ms = left.as_millis().clamp(1, i32::MAX as u128) as i32;
            // SAFETY: poll borrows one valid pollfd and the backend still owns the fd.
            let n = unsafe { libc::poll(&mut ready, 1, ms) };
            if n < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            assert!(
                n > 0 && ready.revents & libc::POLLIN != 0,
                "PipeWire loop not readable"
            );
            break;
        }
    }
    fn dispatch_ready(backend: &Backend, deadline: std::time::Instant) {
        wait_readable(backend, deadline);
        backend.dispatch(Duration::ZERO).unwrap();
    }
    let backend = Backend::connect(Some(name)).unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(5);
    let id = loop {
        dispatch_ready(&backend, end);
        let r = backend.snapshot();
        if let Some(o) = r
            .by_kind(Kind::Sink)
            .find(|o| o.name() == "lawn.private.null" && o.writable && !o.volumes.is_empty())
        {
            break o.id;
        }
        assert!(
            std::time::Instant::now() < end,
            "no fixture node with writable Props"
        );
    };
    backend.set_volume(id, 0.5).unwrap();
    backend.set_muted(id, true).unwrap();
    loop {
        dispatch_ready(&backend, end);
        let r = backend.snapshot();
        let o = r.objects.get(&id).unwrap();
        if o.muted && (o.volume() - 0.5).abs() < 0.001 {
            break;
        }
        assert!(
            std::time::Instant::now() < end,
            "null sink did not confirm volume + mute"
        );
    }
    let wait = |backend: &Backend, pred: &dyn Fn(&Registry) -> bool| {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !pred(&backend.snapshot()) {
            assert!(std::time::Instant::now() < deadline);
            dispatch_ready(backend, deadline)
        }
    };
    backend.set_channel_volumes(id, &[0.25, 0.5]).unwrap();
    wait(&backend, &|r| {
        r.objects[&id]
            .channel_volumes()
            .first()
            .is_some_and(|v| (v - 0.25).abs() < 0.001)
    });
    backend.set_volume(id, 1.).unwrap();
    wait(&backend, &|r| (r.objects[&id].volume() - 1.).abs() < 0.001);
    assert!((backend.snapshot().objects[&id].channel_volumes()[0] - 0.5).abs() < 0.001);
    assert!(backend.set_volume(id, f64::NAN).is_err());
    assert!(backend.set_channel_volume(id, 99, 0.5).is_err());
    assert!(backend.set_channel_volumes(id, &[0.5]).is_err());
    let other = Backend::connect(Some(name)).unwrap();
    wait(&other, &|r| {
        r.objects
            .get(&id)
            .is_some_and(|o| o.writable && o.volumes.len() == 2)
    });
    other.set_volume(id, 0.4).unwrap();
    other.set_muted(id, false).unwrap();
    wait(&other, &|r| {
        (r.objects[&id].volume() - 0.4).abs() < 0.001 && !r.objects[&id].muted
    });
    wait(&backend, &|r| {
        (r.objects[&id].volume() - 0.4).abs() < 0.001 && !r.objects[&id].muted
    });
    let rows = backend.model(Kind::Sink);
    let hotplug=backend.core().create_object::<pw::node::Node>("adapter",&properties!{"factory.name"=>"support.null-audio-sink","node.name"=>"lawn.private.hotplug","media.class"=>"Audio/Sink","node.virtual"=>"true","audio.position"=>"[ FL FR ]"}).unwrap();
    wait(&backend, &|r| {
        r.by_kind(Kind::Sink)
            .any(|o| o.name() == "lawn.private.hotplug")
    });
    assert_eq!(rows.rows().last().unwrap().name(), "lawn.private.hotplug");
    drop(hotplug);
    wait(&backend, &|r| {
        !r.by_kind(Kind::Sink)
            .any(|o| o.name() == "lawn.private.hotplug")
    });
    drop(other);
    drop(backend);
    // A disconnected Session must expose a new retry deadline, clear its
    // live model, and provide a fresh descriptor when it reconnects.
    let mut session = Session::new(Some(name.into()));
    let model = session.model(Kind::Sink);
    session.dispatch(Duration::ZERO).unwrap();
    assert!(session.retry_at().is_none());
    let wait_session = |session: &mut Session| {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !model.rows().iter().any(|o| o.name() == "lawn.private.null") {
            // The Session owns the model, so dispatch with Session rather than Backend.
            wait_readable(session.backend().unwrap(), deadline);
            session.dispatch(Duration::ZERO).unwrap();
        }
    };
    wait_session(&mut session);
    // Inject the same error the core listener reports on daemon loss; this
    // exercises Session's recovery without stopping an external service.
    *session.backend().unwrap().error.borrow_mut() = Some(io::ErrorKind::ConnectionReset.into());
    assert_eq!(
        session.dispatch(Duration::ZERO).unwrap_err().kind(),
        io::ErrorKind::ConnectionReset
    );
    assert!(session.backend().is_none());
    assert!(model.rows().is_empty());
    assert!(session.retry_at().unwrap() > std::time::Instant::now());
    session.dispatch(Duration::ZERO).unwrap();
    assert!(session.backend().is_none());
    // Advance the private fixture's retry deadline without waiting a second.
    session.retry_at = std::time::Instant::now();
    session.dispatch(Duration::ZERO).unwrap();
    assert!(session.retry_at().is_none());
    wait_session(&mut session);
    drop(session);
    for _ in 0..5 {
        let connection = Backend::connect(Some(name)).unwrap();
        wait(&connection, &|r| {
            r.by_kind(Kind::Sink)
                .any(|o| o.name() == "lawn.private.null")
        });
    }
}
thread_local! {static SHARED: RefCell<std::rc::Weak<RefCell<Session>>>=RefCell::new(std::rc::Weak::new());}
/// Reconnect on the creating thread when a daemon is absent or restarts.
/// The caller drives this with its event loop; no worker thread opens hardware.
pub struct Session {
    models: super::model::Models,
    remote: Option<String>,
    connection: Option<Backend>,
    retry_at: std::time::Instant,
}
impl Session {
    /// Single-threaded desktop pages share one session while any page retains it.
    pub fn shared() -> Rc<RefCell<Self>> {
        SHARED.with(|slot| {
            if let Some(old) = slot.borrow().upgrade() {
                return old;
            }
            let next = Rc::new(RefCell::new(Self::new(None)));
            slot.replace(Rc::downgrade(&next));
            next
        })
    }
    pub fn model(&self, kind: Kind) -> Rc<super::AudioModel> {
        self.models.add(
            kind,
            &self
                .connection
                .as_ref()
                .map(Backend::snapshot)
                .unwrap_or_default(),
        )
    }
    pub fn new(remote: Option<String>) -> Self {
        Self {
            remote,
            models: Default::default(),
            connection: None,
            retry_at: std::time::Instant::now(),
        }
    }
    pub fn backend(&self) -> Option<&Backend> {
        self.connection.as_ref()
    }
    /// The earliest connection attempt while disconnected, or `None` while connected.
    ///
    /// An event-driven caller can arm a one-shot timer for this monotonic
    /// deadline and call `dispatch(Duration::ZERO)` when due. After dispatch,
    /// inspect `backend()`: watch the new backend's readiness fd on success,
    /// or reschedule from this method on failure. A disconnect requires
    /// removing the old fd watch even if a new backend later has the same
    /// descriptor number. There is no retry timer while connected.
    pub fn retry_at(&self) -> Option<std::time::Instant> {
        self.connection.is_none().then_some(self.retry_at)
    }
    pub fn dispatch(&mut self, timeout: Duration) -> io::Result<()> {
        let now = std::time::Instant::now();
        if self.connection.is_none() {
            if now < self.retry_at {
                return Ok(());
            }
            self.retry_at = now + Duration::from_secs(1);
            self.connection =
                Some(Backend::connect(self.remote.as_deref()).map_err(io::Error::other)?);
        }
        let result = self.connection.as_ref().unwrap().dispatch(timeout);
        if result.as_ref().is_err_and(|e| {
            matches!(
                e.kind(),
                io::ErrorKind::ConnectionReset | io::ErrorKind::BrokenPipe
            )
        }) {
            self.connection = None;
            self.retry_at = std::time::Instant::now() + Duration::from_secs(1);
        }
        if !self.models.is_empty() {
            self.models.update(
                &self
                    .connection
                    .as_ref()
                    .map(Backend::snapshot)
                    .unwrap_or_default(),
            );
        }
        result
    }
}
#[cfg(test)]
#[test]
fn last_shared_session_releases_and_comes_back_without_connecting() {
    for _ in 0..5 {
        let a = Session::shared();
        let b = Session::shared();
        assert!(Rc::ptr_eq(&a, &b));
        let weak = Rc::downgrade(&a);
        drop(a);
        drop(b);
        assert!(weak.upgrade().is_none())
    }
}

impl AudioObject {
    /// Symbolic SPA channel positions in channel-volume order.
    pub fn channels(&self) -> Vec<String> {
        self.channel_positions
            .iter()
            .map(|&id| match id {
                sys::SPA_AUDIO_CHANNEL_UNKNOWN => "UNK".to_owned(),
                sys::SPA_AUDIO_CHANNEL_LLFE => "LLFR".to_owned(),
                sys::SPA_AUDIO_CHANNEL_NA => "NA".to_owned(),
                sys::SPA_AUDIO_CHANNEL_MONO => "MONO".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FL => "FL".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FR => "FR".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FC => "FC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_LFE => "LFE".to_owned(),
                sys::SPA_AUDIO_CHANNEL_SL => "SL".to_owned(),
                sys::SPA_AUDIO_CHANNEL_SR => "SR".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FLC => "FLC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FRC => "FRC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_RC => "RC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_RL => "RL".to_owned(),
                sys::SPA_AUDIO_CHANNEL_RR => "RR".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TC => "TC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TFL => "TFL".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TFC => "TFC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TFR => "TFR".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TRL => "TRL".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TRC => "TRC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TRR => "TRR".to_owned(),
                sys::SPA_AUDIO_CHANNEL_RLC => "RLC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_RRC => "RRC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FLW => "FLW".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FRW => "FRW".to_owned(),
                sys::SPA_AUDIO_CHANNEL_LFE2 => "LFE2".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FLH => "FLH".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FCH => "FCH".to_owned(),
                sys::SPA_AUDIO_CHANNEL_FRH => "FRH".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TFLC => "TFLC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TFRC => "TFRC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TSL => "TSL".to_owned(),
                sys::SPA_AUDIO_CHANNEL_TSR => "TSR".to_owned(),
                sys::SPA_AUDIO_CHANNEL_RLFE => "RLFE".to_owned(),
                sys::SPA_AUDIO_CHANNEL_BC => "BC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_BLC => "BLC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_BRC => "BRC".to_owned(),
                sys::SPA_AUDIO_CHANNEL_AUX0..=sys::SPA_AUDIO_CHANNEL_AUX63 => {
                    format!("AUX{}", id - sys::SPA_AUDIO_CHANNEL_AUX0)
                }
                _ => "UNKNOWN".to_owned(),
            })
            .collect()
    }
}
#[cfg(test)]
#[test]
fn parse_properties_from_real_spa_pod_bytes() {
    use spa::utils::Id;
    let obj = Object {
        type_: sys::SPA_TYPE_OBJECT_Props,
        id: ParamType::Props.as_raw(),
        properties: vec![
            Property::new(
                sys::SPA_PROP_channelVolumes,
                Value::ValueArray(ValueArray::Float(vec![0.125, 1.])),
            ),
            Property::new(
                sys::SPA_PROP_channelMap,
                Value::ValueArray(ValueArray::Id(vec![
                    Id(sys::SPA_AUDIO_CHANNEL_FL),
                    Id(sys::SPA_AUDIO_CHANNEL_FR),
                ])),
            ),
            Property::new(sys::SPA_PROP_mute, Value::Bool(true)),
        ],
    };
    let data = PodSerializer::serialize(Cursor::new(Vec::new()), &Value::Object(obj))
        .unwrap()
        .0
        .into_inner();
    let (_, Value::Object(obj)) = PodDeserializer::deserialize_any_from(&data).unwrap() else {
        panic!()
    };
    let mut n = AudioObject::from_registry(
        42,
        "Node",
        [
            ("media.class".into(), "Audio/Sink".into()),
            ("node.description".into(), "Test speaker".into()),
        ]
        .into(),
    )
    .unwrap();
    assert!(n.volumes.is_empty());
    update_props(&mut n, &obj);
    assert!(n.muted);
    assert_eq!(n.volume(), 1.);
    assert_eq!(n.channel_volumes(), [0.5, 1.]);
    assert_eq!(n.channels(), ["FL", "FR"]);
    assert_eq!(n.description(), "Test speaker");
    assert_eq!(n.card_index(), None);
}

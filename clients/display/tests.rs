// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
// The original D-Bus signal has eight separate fields; keep its exact signature.
#![allow(clippy::too_many_arguments)]
use super::*;
use crate::test_support as support;
use lawn_toolkit::base::dbus::SignalEmitter;
use std::sync::{Arc, Mutex};
use support::peer::ServiceBus as Bus;
fn bus_client(bus: &Bus) -> DisplayClient {
    DisplayClient::new(bus.connect(), SERVICE)
}
type Actions = Arc<Mutex<Vec<(Vec<String>, u32)>>>;
struct Service {
    actions: Actions,
}
#[zbus::interface(name = "org.cutefish.DisplayConfig1")]
impl Service {
    async fn set_display_power(
        &self,
        ids: Vec<String>,
        power: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> String {
        self.actions.lock().unwrap().push((ids, power));
        Self::operation_finished(&emitter, "unrelated", true, false, 0, "", vec![], 1, 1)
            .await
            .unwrap();
        Self::operation_finished(&emitter, "power", true, false, 0, "", vec![], 1, 1)
            .await
            .unwrap();
        "power".into()
    }
    async fn set_docked_lid_closed(
        &self,
        _v: bool,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> String {
        Self::operation_finished(
            &emitter,
            "lid",
            false,
            false,
            9,
            "no external output",
            vec![],
            1,
            1,
        )
        .await
        .unwrap();
        "lid".into()
    }
    #[allow(clippy::too_many_arguments)]
    #[zbus(signal)]
    async fn operation_finished(
        emitter: &SignalEmitter<'_>,
        token: &str,
        succeeded: bool,
        degraded: bool,
        code: u32,
        message: &str,
        affected: Vec<String>,
        gen_: u64,
        rev: u64,
    ) -> zbus::Result<()>;
    fn get_state(&self) -> State {
        fixture()
    }
    #[allow(clippy::too_many_arguments)]
    async fn apply_configuration(
        &self,
        instance: &str,
        generation: u64,
        revision: u64,
        requests: Vec<DisplayRequest>,
        primary: &str,
        placements: Vec<Placement>,
        _groups: MirrorGroups,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> String {
        assert_eq!(
            (instance, generation, revision, primary),
            ("demo", 3, 8, "A")
        );
        assert_eq!(requests.len(), 2);
        assert_eq!(placements.len(), 1);
        Self::operation_finished(
            &emitter,
            "preview",
            true,
            false,
            0,
            "",
            vec!["A".into()],
            3,
            8,
        )
        .await
        .unwrap();
        "preview".into()
    }
}
fn fixture() -> State {
    let make = |id: &str| PhysicalDisplay {
        session_id: id.into(),
        persistent_key: String::new(),
        port_key: String::new(),
        edid_key: String::new(),
        connector_name: format!("DP-{id}"),
        device_path: String::new(),
        base_connector_key: String::new(),
        path_topology: vec![],
        make: String::new(),
        model: "LCD".into(),
        physical_width_mm: 0,
        physical_height_mm: 0,
        connection_type: 0,
        capabilities: COLOR_TRANSFORM,
        recommended_scale120: 150,
        modes: vec![
            Mode {
                width: 1920,
                height: 1080,
                refresh_milli_hz: 60000,
                current: true,
                preferred: true,
                ..Default::default()
            },
            Mode {
                width: 1280,
                height: 720,
                refresh_milli_hz: 120000,
                ..Default::default()
            },
            Mode {
                width: 1280,
                height: 720,
                refresh_milli_hz: 60000,
                ..Default::default()
            },
        ],
    };
    let logical = |id: &str, x: i32| LogicalDisplay {
        id: id.into(),
        wayland_name: id.into(),
        destinations: vec![id.into()],
        x,
        y: 0,
        width: 1920,
        height: 1080,
        work_x: x,
        work_y: 0,
        work_width: 1920,
        work_height: 1080,
        scale120: 120,
        rotation: 0,
        primary: x == 0,
    };
    State {
        instance_id: "demo".into(),
        seat_id: "seat0".into(),
        topology_generation: 3,
        applied_revision: 8,
        physical: vec![make("A"), make("B")],
        logical: vec![logical("A", 0), logical("B", 1920)],
        placements: vec![Placement {
            display_id: "B".into(),
            parent_id: "A".into(),
            edge: 1,
            offset: 0,
        }],
        ..Default::default()
    }
}
#[test]
fn private_bus_early_operation_and_unrelated_result() {
    let bus = Bus::new();
    let actions = Actions::default();
    let _server = bus.serve(
        PATH,
        SERVICE,
        Service {
            actions: actions.clone(),
        },
    );
    let c = bus_client(&bus);
    let r = async_io::block_on(c.set_display_power(false)).unwrap();
    assert!(r.succeeded);
    assert_eq!(r.token, "power");
    assert_eq!(*actions.lock().unwrap(), [(vec![], 1)]);
    let r = async_io::block_on(c.set_docked_lid_closed(true)).unwrap();
    assert!(!r.succeeded);
    assert_eq!(r.error_code, 9);
}
#[test]
fn private_bus_missing_service_never_returns_success() {
    let bus = Bus::new();
    let c = bus_client(&bus);
    assert!(async_io::block_on(c.set_display_power(true)).is_err());
}
#[test]
fn private_bus_roundtrips_state_and_configuration() {
    let bus = Bus::new();
    let _server = bus.serve(
        PATH,
        SERVICE,
        Service {
            actions: Default::default(),
        },
    );
    let mut c = bus_client(&bus);
    let state = async_io::block_on(c.state()).unwrap();
    assert_eq!(state, fixture());
    assert!(state.night_light_available());
    let mut m = OutputModel::default();
    m.set_state(&state);
    assert!(m.set_resolution(0, 1));
    let result = async_io::block_on(c.apply(
        &state,
        &m.requests(),
        m.primary(),
        &m.placements(),
        &m.mirror_groups(),
        m.needs_confirmation(),
    ))
    .unwrap();
    assert_eq!(result.token, "preview");
    assert!(result.succeeded);
}
#[test]
fn draft_preserves_rows_unedited_placement_and_rejects_last_disable() {
    let mut m = OutputModel::default();
    let mut s = fixture();
    m.set_state(&s);
    s.physical.reverse();
    m.set_state(&s);
    assert_eq!(m.rows()[0].id(), "A");
    assert!(!m.dirty());
    assert!(m.set_scale(0, 1.5));
    assert_eq!(m.placements(), s.placements);
    assert!(!m.needs_confirmation());
    assert!(m.set_enabled(0, false));
    assert_eq!(m.primary(), "B");
    assert!(!m.set_enabled(1, false));
    m.discard();
    assert!(!m.dirty());
    assert_eq!(m.primary(), "A");
}
#[test]
fn mode_change_keeps_nearest_refresh_rate() {
    let mut m = OutputModel::default();
    m.set_state(&fixture());
    assert_eq!(m.rows()[0].recommended_resolution_index(), Some(0));
    assert!(m.set_resolution(0, 1));
    assert!(m.needs_confirmation());
    assert_eq!(m.rows()[0].selected_mode().unwrap().refresh_milli_hz, 60000);
    assert!(m.set_refresh_rate(0, 1));
    assert_eq!(m.requests()[0].mode.refresh_milli_hz, 120000);
}
#[test]
fn mirrors_and_placement_use_primary_and_edges() {
    let mut m = OutputModel::default();
    m.set_state(&fixture());
    assert!(m.set_mirror_source(0, Some(1)));
    assert_eq!(m.primary(), "B");
    assert_eq!(m.mirror_groups(), [vec!["B", "A"]]);
    assert!(m.placements().is_empty());
    m.discard();
    assert!(m.set_position(1, (-1920, 33)));
    assert_eq!(
        m.placements()[0],
        Placement {
            display_id: "B".into(),
            parent_id: "A".into(),
            edge: 3,
            offset: 33
        }
    );
}

#[test]
fn get_state_accepts_separate_top_level_cpp_arguments() {
    let s = fixture();
    let body = (
        &s.instance_id,
        &s.seat_id,
        s.topology_generation,
        s.applied_revision,
        &s.physical,
        &s.logical,
        &s.placements,
        &s.preview_token,
        s.preview_deadline_ms,
    );
    let msg = zbus::Message::signal(PATH, INTERFACE, "StubReply")
        .unwrap()
        .build(&body)
        .unwrap();
    assert_eq!(msg.body().deserialize::<State>().unwrap(), s);
}
#[path = "output_tests.rs"]
mod output_tests;

/// The fake records acceptance but intentionally does not signal a verdict.
/// Tests drive the later verdict / restart through the private connection.
#[derive(Clone, Default)]
struct Deferred {
    seen: Arc<Mutex<Vec<(String, u32)>>>,
    light: Arc<Mutex<Vec<(f64, u32, bool)>>>,
}
#[zbus::interface(name = "org.cutefish.DisplayConfig1")]
impl Deferred {
    fn set_display_power(&self, _ids: Vec<String>, state: u32) -> String {
        let token = format!("power{state}");
        self.seen.lock().unwrap().push((token.clone(), state));
        token
    }
    fn set_docked_lid_closed(&self, v: bool) -> String {
        let token = format!("lid{v}");
        self.seen.lock().unwrap().push((token.clone(), 2));
        token
    }
    fn set_night_light(
        &self,
        strength: f64,
        duration_ms: u32,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) {
        self.light.lock().unwrap().push((
            strength,
            duration_ms,
            header
                .primary()
                .flags()
                .contains(zbus::message::Flags::NoReplyExpected),
        ))
    }
}
async fn wait_seen(s: &Deferred, n: usize) {
    let start = std::time::Instant::now();
    while s.seen.lock().unwrap().len() < n {
        assert!(start.elapsed() < Duration::from_secs(2));
        async_io::Timer::after(Duration::from_millis(1)).await;
    }
    async_io::Timer::after(Duration::from_millis(10)).await;
}
#[test]
fn sends_the_night_light() {
    let bus = Bus::new();
    let service = Deferred::default();
    let _s = bus.serve(PATH, SERVICE, service.clone());
    let client = bus_client(&bus);
    async_io::block_on(client.set_night_light(0.25, 60000)).unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(2);
    while service.light.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1))
    }
    assert_eq!(*service.light.lock().unwrap(), [(0.25, 60000, true)]);
}
#[test]
fn later_verdict_is_not_the_acceptance_reply() {
    let bus = Bus::new();
    let service = Deferred::default();
    let server = bus.serve(PATH, SERVICE, service.clone());
    let c = bus_client(&bus);
    let (out, ()) = async_io::block_on(future::zip(c.set_docked_lid_closed(true), async {
        wait_seen(&service, 1).await;
        server
            .emit_signal(
                PATH,
                INTERFACE,
                "OperationFinished",
                &(
                    "lidtrue",
                    false,
                    false,
                    9u32,
                    "NoEnabledOutput",
                    Vec::<String>::new(),
                    1u64,
                    8u64,
                ),
            )
            .await
            .unwrap();
    }));
    let out = out.unwrap();
    assert!(!out.succeeded);
    assert_eq!(out.error_code, 9);
}
#[test]
fn each_concurrent_request_gets_its_own_result() {
    let bus = Bus::new();
    let service = Deferred::default();
    let server = bus.serve(PATH, SERVICE, service.clone());
    let c = bus_client(&bus);
    let ((p, l), ()) = async_io::block_on(future::zip(
        future::zip(c.set_display_power(false), c.set_docked_lid_closed(false)),
        async {
            wait_seen(&service, 2).await;
            for (tok, ok, code) in [("lidfalse", false, 9u32), ("power1", true, 0u32)] {
                server
                    .emit_signal(
                        PATH,
                        INTERFACE,
                        "OperationFinished",
                        &(tok, ok, false, code, "", Vec::<String>::new(), 1u64, 1u64),
                    )
                    .await
                    .unwrap();
            }
        },
    ));
    assert!(p.unwrap().succeeded);
    assert_eq!(l.unwrap().error_code, 9);
}
#[test]
fn losing_service_fails_pending_request() {
    let bus = Bus::new();
    let service = Deferred::default();
    let server = bus.serve(PATH, SERVICE, service.clone());
    let c = bus_client(&bus);
    let (op, ()) = async_io::block_on(future::zip(c.set_display_power(true), async {
        wait_seen(&service, 1).await;
        match &bus {
            Bus::Daemon(_) => assert!(server.release_name(SERVICE).await.unwrap()),
            Bus::Peer { .. } => server
                .emit_signal(
                    BUS_PATH,
                    BUS,
                    "NameOwnerChanged",
                    &(SERVICE, server.unique_name(), ""),
                )
                .await
                .unwrap(),
        }
    }));
    assert_eq!(
        op.unwrap_err().name,
        "org.freedesktop.DBus.Error.Disconnected"
    );
}

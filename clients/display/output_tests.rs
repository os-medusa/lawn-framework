// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Model scenarios ported from clients/display/tests/output_model_test.cpp.
use super::{DisplayRequest, Mode, OutputModel, Placement, Rotation, State, fixture};

fn extended(n: usize) -> State {
    let source = fixture();
    let mut s = State {
        instance_id: source.instance_id.clone(),
        ..Default::default()
    };
    for i in 0..n {
        let id = i.to_string();
        let mut p = source.physical[0].clone();
        p.session_id = id.clone();
        p.modes.truncate(1);
        p.connector_name = format!("DP-{i}");
        s.physical.push(p);
        let mut l = source.logical[0].clone();
        l.id = id.clone();
        l.destinations = vec![id];
        l.primary = i == 0;
        l.x = (i as i32) * 1920;
        s.logical.push(l)
    }
    s
}
fn model(s: &State) -> OutputModel {
    let mut m = OutputModel::default();
    m.set_state(s);
    m
}
#[test]
fn state_refresh_keeps_rows_and_layout() {
    let mut s = extended(3);
    s.logical[1].x = -1920;
    s.logical[2].x = 0;
    s.logical[2].y = 1080;
    s.placements = vec![
        Placement {
            display_id: "1".into(),
            parent_id: "0".into(),
            edge: 3,
            offset: 0,
        },
        Placement {
            display_id: "2".into(),
            parent_id: "0".into(),
            edge: 2,
            offset: 0,
        },
    ];
    let mut m = model(&s);
    assert!(m.set_scale(1, 1.25));
    assert_eq!(m.placements(), s.placements);
    s.physical.reverse();
    m.set_state(&s);
    assert_eq!(m.rows()[1].id(), "1");
}
#[test]
fn only_mode_changes_need_confirmation() {
    let mut s = extended(2);
    s.physical[0].connection_type = 1;
    for p in &mut s.physical {
        p.modes.push(Mode {
            width: 1280,
            height: 720,
            refresh_milli_hz: 60000,
            ..Default::default()
        })
    }
    let mut m = model(&s);
    assert!(!m.needs_confirmation());
    assert!(m.set_scale(1, 1.25));
    assert!(!m.needs_confirmation());
    assert!(m.set_resolution(0, 1));
    assert!(m.needs_confirmation());
    assert!(m.set_resolution(0, 0));
    assert!(!m.needs_confirmation());
    assert!(m.set_resolution(1, 1));
    assert!(m.needs_confirmation());
    assert!(m.set_enabled(1, false));
    assert!(!m.needs_confirmation());
    m.discard();
    assert!(!m.needs_confirmation());
    for mode in &mut s.physical[1].modes {
        mode.current = false
    }
    s.logical.pop();
    m.set_state(&s);
    assert!(m.set_enabled(1, true));
    assert!(!m.needs_confirmation());
}
#[test]
fn mirroring_the_primary_hands_it_to_the_source() {
    let mut m = model(&extended(3));
    assert!(m.set_mirror_source(0, Some(1)));
    assert_eq!(m.primary(), "1");
    assert_eq!(
        m.placements()
            .iter()
            .map(|p| (p.display_id.as_str(), p.parent_id.as_str()))
            .collect::<Vec<_>>(),
        [("2", "1")]
    );
}
#[test]
fn mirroring_primary_needs_an_extended_source() {
    let mut off = extended(3);
    off.logical.remove(1);
    let mut mirrored = off.clone();
    mirrored.logical[1].destinations.push("1".into());
    for s in [off, mirrored] {
        let mut m = model(&s);
        assert!(m.set_mirror_source(0, Some(1)));
        assert_eq!(m.primary(), "0")
    }
}
#[test]
fn switching_off_mirror_source_keeps_mirrors_on() {
    let mut s = extended(2);
    s.logical.pop();
    s.logical[0].destinations.push("1".into());
    let mut m = model(&s);
    assert!(m.set_enabled(0, false));
    assert!(m.rows()[1].enabled);
    assert!(m.rows()[1].mirror_source.is_empty());
    assert!(m.mirror_groups().is_empty());
    assert_eq!(m.primary(), "1");
}
#[test]
fn mirroring_mirror_source_moves_its_mirrors() {
    let mut s = extended(3);
    s.logical.remove(1);
    s.logical[0].destinations.push("1".into());
    let mut m = model(&s);
    assert!(m.set_mirror_source(0, Some(2)));
    assert_eq!(m.mirror_groups(), [vec!["2", "0", "1"]]);
    assert_eq!(m.primary(), "2");
    m.set_state(&s);
    assert!(m.set_mirror_source(0, Some(1)));
    assert_eq!(m.mirror_groups(), [vec!["1", "0"]]);
    assert_eq!(m.primary(), "1");
}
#[test]
fn selected_resolution_and_refresh_stay_consistent() {
    let mut s = extended(1);
    let mut fast = s.physical[0].modes[0].clone();
    fast.current = false;
    fast.refresh_milli_hz = 144000;
    s.physical[0].modes.push(fast);
    s.physical[0].modes.push(Mode {
        width: 1280,
        height: 720,
        refresh_milli_hz: 60000,
        ..Default::default()
    });
    let mut m = model(&s);
    assert!(m.set_refresh_rate(0, 1));
    assert_eq!(m.requests()[0].mode.refresh_milli_hz, 144000);
    assert_eq!(m.rows()[0].refresh_labels(), ["60.00 Hz", "144.00 Hz"]);
    assert!(m.set_resolution(0, 1));
    assert_eq!(m.rows()[0].refresh_rate_index(), Some(0));
    assert_eq!(
        m.rows()[0].resolution_labels(),
        ["1920 × 1080", "1280 × 720"]
    );
}
#[test]
fn external_state_does_not_become_an_edit() {
    let mut m = OutputModel::default();
    m.set_state(&State::default());
    assert!(!m.dirty());
    m.set_state(&extended(1));
    assert!(!m.dirty());
}
#[test]
fn recommendations_follow_the_compositor() {
    let mut s = extended(1);
    s.physical[0].recommended_scale120 = 180;
    s.physical[0].modes[0].preferred = false;
    s.physical[0].modes.push(Mode {
        width: 3840,
        height: 2160,
        preferred: true,
        ..Default::default()
    });
    let m = model(&s);
    assert_eq!(m.rows()[0].recommended_scale(), 1.5);
    assert_eq!(m.rows()[0].recommended_resolution_index(), Some(0));
}
#[test]
fn screens_are_named_for_people() {
    let mut s = extended(4);
    for (p, (connector, name, t)) in s.physical.iter_mut().zip([
        ("eDP-1", "eDP-1", 1),
        ("DP-1", "DELL U2720Q", 2),
        ("DP-2", "DELL U2720Q", 2),
        ("HDMI-A-1", "", 2),
    ]) {
        p.connector_name = connector.into();
        p.model = name.into();
        p.connection_type = t
    }
    let m = model(&s);
    assert_eq!(
        (0..4).map(|i| m.name(i).unwrap()).collect::<Vec<_>>(),
        [
            "Built-in Display",
            "DELL U2720Q (DP-1)",
            "DELL U2720Q (DP-2)",
            "HDMI-A-1"
        ]
    );
    assert_eq!(
        m.replication_sources(3),
        [
            "Extend",
            "Built-in Display",
            "DELL U2720Q (DP-1)",
            "DELL U2720Q (DP-2)"
        ]
    );
}
#[test]
fn rotations_map_both_ways() {
    let mut m = model(&extended(1));
    assert_eq!(m.rows()[0].orientation(), Some(Rotation::None));
    assert!(m.set_orientation(0, Rotation::Right));
    assert_eq!(m.rows()[0].orientation(), Some(Rotation::Right));
    assert!(matches!(
        m.requests()[0],
        DisplayRequest { rotation: 3, .. }
    ));
    assert!(Rotation::try_from(3).is_err());
    assert!(!m.set_scale(0, 0.5));
}

// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::{AudioObject, CardState, Choice, Registry};
use pipewire::spa::{
    param::ParamType,
    pod::{Object, Value, ValueArray},
    sys,
};
pub(super) fn route_param(
    r: &mut Registry,
    id: u32,
    t: ParamType,
    slot: u32,
    p: &Object,
) -> Option<(i32, Object)> {
    let field = |k| p.properties.iter().find(|x| x.key == k).map(|x| &x.value);
    let int = |k| match field(k) {
        Some(Value::Int(i)) => Some(*i),
        _ => None,
    };
    let ident = |k| match field(k) {
        Some(Value::Id(i)) => Some(i.0),
        _ => None,
    };
    let text = |k| match field(k) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    let ints = |k| match field(k) {
        Some(Value::ValueArray(ValueArray::Int(a))) => a.iter().copied().take(64).collect(),
        _ => vec![],
    };
    let card = r.cards.entry(id).or_default();
    let profile = t == ParamType::EnumProfile || t == ParamType::Profile;
    if profile && p.type_ != sys::SPA_TYPE_OBJECT_ParamProfile
        || !profile && p.type_ != sys::SPA_TYPE_OBJECT_ParamRoute
    {
        return None;
    }
    let (idx, name, desc, priority, available) = if profile {
        (
            sys::SPA_PARAM_PROFILE_index,
            sys::SPA_PARAM_PROFILE_name,
            sys::SPA_PARAM_PROFILE_description,
            sys::SPA_PARAM_PROFILE_priority,
            sys::SPA_PARAM_PROFILE_available,
        )
    } else {
        (
            sys::SPA_PARAM_ROUTE_index,
            sys::SPA_PARAM_ROUTE_name,
            sys::SPA_PARAM_ROUTE_description,
            sys::SPA_PARAM_ROUTE_priority,
            sys::SPA_PARAM_ROUTE_available,
        )
    };
    let idx = int(idx)?;
    if t == ParamType::Profile {
        if card.profile != Some(idx) {
            card.active_routes.clear();
            card.route_with_props.clear()
        }
        card.profile = Some(idx);
        return None;
    }
    if t == ParamType::Route {
        let dev = int(sys::SPA_PARAM_ROUTE_device)?;
        card.active_routes.insert(dev, idx);
        return match field(sys::SPA_PARAM_ROUTE_props) {
            Some(Value::Object(o)) => {
                card.route_with_props.insert(dev);
                Some((dev, o.clone()))
            }
            _ if card.route_with_props.remove(&dev) => None,
            _ => None,
        };
    }
    let choice = Choice {
        index: idx,
        name: text(name),
        description: text(desc),
        priority: int(priority).unwrap_or_default(),
        availability: match ident(available) {
            Some(sys::SPA_PARAM_AVAILABILITY_yes) => super::Availability::Available,
            Some(sys::SPA_PARAM_AVAILABILITY_no) => super::Availability::Unavailable,
            _ => super::Availability::Unknown,
        },
        direction: ident(sys::SPA_PARAM_ROUTE_direction).unwrap_or(1),
        devices: ints(sys::SPA_PARAM_ROUTE_devices),
        profiles: ints(sys::SPA_PARAM_ROUTE_profiles),
    };
    let list = if profile {
        &mut card.profiles
    } else {
        &mut card.routes
    };
    if slot == 0 {
        list.clear()
    }
    if let Some(existing) = list.iter_mut().find(|c| c.index == idx) {
        *existing = choice
    } else {
        list.push(choice)
    }
    None
}
pub(super) fn active_route(r: &Registry, n: &AudioObject) -> Option<(u32, i32, i32)> {
    let id = n.card_index()?;
    let dev = n.profile_device()?;
    let card: &CardState = r.cards.get(&id)?;
    Some((id, dev, *card.active_routes.get(&dev)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pipewire::spa::pod::Property;
    fn ints(k: u32, v: i32) -> Property {
        Property::new(k, Value::Int(v))
    }
    fn pod(t: u32, v: Vec<Property>) -> Object {
        Object {
            type_: t,
            id: 0,
            properties: v,
        }
    }
    #[test]
    fn card_routes_are_filtered_and_profile_change_invalidates_active_route() {
        let mut r = Registry::default();
        let node = AudioObject::from_registry(
            1,
            "Node",
            [
                ("media.class".into(), "Audio/Sink".into()),
                ("device.id".into(), "10".into()),
                ("card.profile.device".into(), "7".into()),
            ]
            .into(),
        )
        .unwrap();
        let profile = |v| {
            pod(
                sys::SPA_TYPE_OBJECT_ParamProfile,
                vec![ints(sys::SPA_PARAM_PROFILE_index, v)],
            )
        };
        route_param(&mut r, 10, ParamType::Profile, 0, &profile(4));
        let route = pod(
            sys::SPA_TYPE_OBJECT_ParamRoute,
            vec![
                ints(sys::SPA_PARAM_ROUTE_index, 22),
                ints(sys::SPA_PARAM_ROUTE_device, 7),
                Property::new(
                    sys::SPA_PARAM_ROUTE_profiles,
                    Value::ValueArray(ValueArray::Int(vec![4])),
                ),
                Property::new(
                    sys::SPA_PARAM_ROUTE_devices,
                    Value::ValueArray(ValueArray::Int(vec![7])),
                ),
                Property::new(
                    sys::SPA_PARAM_ROUTE_description,
                    Value::String("Speakers".into()),
                ),
            ],
        );
        route_param(&mut r, 10, ParamType::EnumRoute, 0, &route);
        route_param(&mut r, 10, ParamType::Route, 0, &route);
        assert_eq!(r.display_name(&node), "Speakers");
        assert_eq!(active_route(&r, &node), Some((10, 7, 22)));
        route_param(&mut r, 10, ParamType::Profile, 0, &profile(3));
        assert!(active_route(&r, &node).is_none());
        assert!(r.ports(&node).is_empty());
    }
}
#[cfg(test)]
#[test]
fn profile_choice_is_deduplicated_and_availability_preserved() {
    use super::Availability;
    use pipewire::spa::{pod::Property, utils::Id};
    let mut r = Registry::default();
    let p = Object {
        type_: sys::SPA_TYPE_OBJECT_ParamProfile,
        id: 0,
        properties: vec![
            Property::new(sys::SPA_PARAM_PROFILE_index, Value::Int(7)),
            Property::new(sys::SPA_PARAM_PROFILE_name, Value::String("stereo".into())),
            Property::new(
                sys::SPA_PARAM_PROFILE_available,
                Value::Id(Id(sys::SPA_PARAM_AVAILABILITY_yes)),
            ),
        ],
    };
    route_param(&mut r, 99, ParamType::EnumProfile, 0, &p);
    route_param(&mut r, 99, ParamType::EnumProfile, 1, &p);
    route_param(&mut r, 99, ParamType::Profile, 0, &p);
    let c = &r.cards[&99];
    assert_eq!(c.profiles.len(), 1);
    assert_eq!(c.active_profile_row(), Some(0));
    assert_eq!(c.profiles[0].availability, Availability::Available);
}

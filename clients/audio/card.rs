// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::{AudioObject, Kind, Registry};
use std::collections::BTreeMap;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Availability {
    #[default]
    Unknown,
    Available,
    Unavailable,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Choice {
    pub index: i32,
    pub name: String,
    pub description: String,
    pub priority: i32,
    pub availability: Availability,
    pub direction: u32,
    pub devices: Vec<i32>,
    pub profiles: Vec<i32>,
}
#[derive(Default, Debug, Clone, PartialEq)]
pub struct CardState {
    pub profiles: Vec<Choice>,
    pub routes: Vec<Choice>,
    pub profile: Option<i32>,
    pub active_routes: BTreeMap<i32, i32>,
    pub(crate) route_with_props: std::collections::BTreeSet<i32>,
}
impl CardState {
    pub fn active_profile_row(&self) -> Option<usize> {
        self.profiles
            .iter()
            .position(|c| Some(c.index) == self.profile)
    }
}
impl Registry {
    pub fn ports(&self, node: &AudioObject) -> Vec<&Choice> {
        let Some(card) = node.card_index().and_then(|id| self.cards.get(&id)) else {
            return vec![];
        };
        let dir = match node.kind {
            Kind::Sink => 1,
            Kind::Source => 0,
            _ => return vec![],
        };
        let dev = node.profile_device();
        card.routes
            .iter()
            .filter(|r| {
                r.direction == dir
                    && (r.devices.is_empty() || dev.is_some_and(|d| r.devices.contains(&d)))
                    && (r.profiles.is_empty()
                        || card.profile.is_some_and(|p| r.profiles.contains(&p)))
            })
            .collect()
    }
    pub fn active_port(&self, node: &AudioObject) -> Option<&Choice> {
        let card = self.cards.get(&node.card_index()?)?;
        let idx = card.active_routes.get(&node.profile_device()?)?;
        self.ports(node).into_iter().find(|c| c.index == *idx)
    }
    pub fn display_name<'a>(&'a self, node: &'a AudioObject) -> &'a str {
        let bus = node
            .card_index()
            .and_then(|id| self.objects.get(&id))
            .map_or("", |o| o.property("device.bus"));
        if !node.is_virtual()
            && !matches!(bus, "usb" | "bluetooth")
            && let Some(p) = self.active_port(node).filter(|p| !p.description.is_empty())
        {
            return &p.description;
        }
        node.description()
    }
}
impl AudioObject {
    pub fn profile_device(&self) -> Option<i32> {
        let text = self.property("card.profile.device");
        if text.starts_with('+') {
            None
        } else {
            text.parse().ok()
        }
    }
}

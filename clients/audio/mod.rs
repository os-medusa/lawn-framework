// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Headless model of a PipeWire registry. No connection is opened by default.
use std::collections::BTreeMap;

#[cfg(feature = "native-audio")]
mod monitor;
#[cfg(feature = "native-audio")]
mod native;
#[cfg(feature = "native-audio")]
mod params;
#[cfg(feature = "native-audio")]
pub use monitor::VolumeMonitor;
#[cfg(feature = "native-audio")]
pub use native::{Backend, Session};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sink,
    Source,
    Playback,
    Capture,
    Card,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Unknown,
    Running,
    Idle,
    Suspended,
}
mod card;
mod model;
pub use card::{Availability, CardState, Choice};
pub use model::AudioModel;
pub type Properties = BTreeMap<String, String>;
impl Kind {
    fn classify(interface: &str, props: &Properties) -> Option<Self> {
        let name = props.get("node.name").map(String::as_str).unwrap_or("");
        if name.starts_with("cutefish.internal.") || name == "auto_null" {
            return None;
        }
        match (interface, props.get("media.class")?.as_str()) {
            ("Node", "Audio/Sink") => Some(Self::Sink),
            ("Node", "Audio/Source" | "Audio/Source/Virtual") => Some(Self::Source),
            ("Node", "Stream/Output/Audio") => Some(Self::Playback),
            ("Node", "Stream/Input/Audio") => Some(Self::Capture),
            ("Device", "Audio/Device") => Some(Self::Card),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct AudioObject {
    pub id: u32,
    pub kind: Kind,
    pub properties: Properties,
    pub state: State,
    pub volumes: Vec<f32>,
    pub muted: bool,
    pub writable: bool,
    pub channel_volume: bool,
    /// SPA audio channel IDs in channel-volume order.
    pub channel_positions: Vec<u32>,
}
pub fn from_linear(v: f32) -> f64 {
    if v.is_finite() {
        f64::from(v.max(0.0)).cbrt()
    } else {
        0.0
    }
}
pub fn to_linear(v: f64) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.5).powi(3) as f32
    } else {
        0.0
    }
}
impl AudioObject {
    pub fn from_registry(id: u32, interface: &str, properties: Properties) -> Option<Self> {
        Some(Self {
            id,
            kind: Kind::classify(interface, &properties)?,
            properties,
            state: State::Unknown,
            volumes: vec![],
            muted: false,
            writable: false,
            channel_volume: false,
            channel_positions: Vec::new(),
        })
    }
    pub fn property(&self, key: &str) -> &str {
        self.properties.get(key).map_or("", String::as_str)
    }
    pub fn name(&self) -> &str {
        self.property(if self.kind == Kind::Card {
            "device.name"
        } else {
            "node.name"
        })
    }
    pub fn description(&self) -> &str {
        let keys: &[&str] = if self.kind == Kind::Card {
            &["device.description", "device.nick", "device.name"]
        } else {
            &[
                "node.description",
                "node.nick",
                "media.name",
                "application.name",
                "node.name",
            ]
        };
        keys.iter()
            .map(|k| self.property(k))
            .find(|v| !v.is_empty())
            .unwrap_or("")
    }
    pub fn icon_name(&self) -> &str {
        self.properties
            .get("device.icon-name")
            .or_else(|| self.properties.get("application.icon-name"))
            .map(String::as_str)
            .unwrap_or(match self.kind {
                Kind::Source | Kind::Capture => "audio-input-microphone",
                _ => "audio-card",
            })
    }
    pub fn card_index(&self) -> Option<u32> {
        strict_id(self.property("device.id"))
    }
    pub fn is_virtual(&self) -> bool {
        self.property("node.virtual") == "true" || !self.properties.contains_key("device.id")
    }
    pub fn is_corked(&self) -> bool {
        self.state != State::Running
    }
    pub fn volume(&self) -> f64 {
        from_linear(self.volumes.iter().copied().fold(0.0, f32::max))
    }
    pub fn channel_volumes(&self) -> Vec<f64> {
        self.volumes.iter().copied().map(from_linear).collect()
    }
    /// Keep the balance across channels; zero-volume channels rise together from silence.
    pub fn scaled_channels(&self, volume: f64) -> Option<Vec<f32>> {
        if !self.writable || self.volumes.is_empty() || !volume.is_finite() {
            return None;
        }
        let max = self.volumes.iter().copied().fold(0.0, f32::max);
        let target = to_linear(volume);
        Some(
            self.volumes
                .iter()
                .map(|v| if max > 0.0 { v / max * target } else { target })
                .collect(),
        )
    }
}
fn strict_id(text: &str) -> Option<u32> {
    if text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}
#[derive(Debug, Default, Clone)]
pub struct Registry {
    arrivals: Vec<u32>,
    pub cards: BTreeMap<u32, CardState>,
    pub objects: BTreeMap<u32, AudioObject>,
    pub links: BTreeMap<u32, (u32, u32)>,
    pub default_sink: String,
    pub default_source: String,
}
impl Registry {
    pub fn upsert(&mut self, o: AudioObject) {
        if !self.objects.contains_key(&o.id) {
            self.arrivals.push(o.id)
        }
        self.objects.insert(o.id, o);
    }
    pub fn remove_object(&mut self, id: u32) {
        self.arrivals.retain(|x| *x != id);
        self.objects.remove(&id);
    }

    pub fn by_kind(&self, k: Kind) -> impl Iterator<Item = &AudioObject> {
        self.objects.values().filter(move |o| o.kind == k)
    }
    pub fn default_node(&self, k: Kind) -> Option<&AudioObject> {
        let name = match k {
            Kind::Sink => &self.default_sink,
            Kind::Source => &self.default_source,
            _ => return None,
        };
        self.by_kind(k).find(|o| o.name() == name)
    }
    pub fn stream_device(&self, stream: u32) -> Option<&AudioObject> {
        let k = self.objects.get(&stream)?.kind;
        self.links.values().find_map(|&(out, input)| {
            let (id, expected) = match k {
                Kind::Playback if out == stream => (input, Kind::Sink),
                Kind::Capture if input == stream => (out, Kind::Source),
                _ => return None,
            };
            self.objects.get(&id).filter(|n| n.kind == expected)
        })
    }
}
/// Peak envelope for mono float samples at 48 kHz, falling 30 dB/s. Takes only supplied samples.
#[derive(Default, Debug)]
pub struct PeakMeter(f64);
impl PeakMeter {
    pub fn level(&self) -> f64 {
        self.0
    }
    pub fn reset(&mut self) {
        self.0 = 0.0
    }
    pub fn process(&mut self, samples: &[f32]) -> f64 {
        if !samples.is_empty() {
            let peak = samples
                .iter()
                .copied()
                .filter(|x| x.is_finite())
                .map(|x| f64::from(x.abs()))
                .fold(0.0, f64::max);
            self.0 = peak
                .max(self.0 * 10_f64.powf(-1.5 * samples.len() as f64 / 48000.))
                .clamp(0., 1.)
        }
        self.0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn obj(id: u32, class: &str, name: &str) -> Option<AudioObject> {
        AudioObject::from_registry(
            id,
            "Node",
            [
                ("media.class".into(), class.into()),
                ("node.name".into(), name.into()),
            ]
            .into(),
        )
    }
    #[test]
    fn filters_internal_and_dummy() {
        assert!(obj(1, "Audio/Sink", "auto_null").is_none());
        assert!(obj(1, "Stream/Input/Audio", "cutefish.internal.monitor").is_none());
        assert!(obj(1, "Video/Source", "cam").is_none());
        assert_eq!(
            obj(1, "Audio/Source/Virtual", "a").unwrap().kind,
            Kind::Source
        )
    }
    #[test]
    fn scale_and_balance() {
        let mut a = obj(5, "Audio/Sink", "speaker").unwrap();
        a.volumes = vec![0.125, 1.];
        assert!(a.scaled_channels(0.5).is_none());
        a.writable = true;
        assert_eq!(a.channel_volumes(), [0.5, 1.]);
        assert_eq!(a.scaled_channels(0.5).unwrap(), [0.015625, 0.125]);
        assert_eq!(to_linear(2.), 3.375);
        assert_eq!(from_linear(f32::NAN), 0.);
        assert!(a.scaled_channels(f64::NAN).is_none());
        a.volumes.fill(0.);
        assert_eq!(a.scaled_channels(1.).unwrap(), [1., 1.]);
    }
    #[test]
    fn defaults_and_streams_are_directional() {
        let mut r = Registry {
            default_sink: "monitor".into(),
            ..Default::default()
        };
        for o in [
            obj(4, "Stream/Output/Audio", "player"),
            obj(5, "Audio/Sink", "monitor"),
            obj(6, "Audio/Source", "mic"),
        ]
        .into_iter()
        .flatten()
        {
            r.objects.insert(o.id, o);
        }
        r.links.insert(1, (6, 4));
        r.links.insert(2, (4, 5));
        assert_eq!(r.stream_device(4).unwrap().id, 5);
        assert_eq!(r.default_node(Kind::Sink).unwrap().id, 5);
        r.objects.remove(&5);
        assert!(r.stream_device(4).is_none());
    }
    #[test]
    fn peak_meter_decay_and_invalid_numbers() {
        let mut m = PeakMeter::default();
        assert_eq!(m.process(&[0., f32::NAN, -1.1]), 1.);
        assert!((m.process(&vec![0.; 48000]) - 10_f64.powf(-1.5)).abs() < 1e-8);
        m.reset();
        assert_eq!(m.process(&[]), 0.);
    }
}

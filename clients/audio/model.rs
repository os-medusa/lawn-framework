// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use super::{AudioObject, Kind, Registry};
use lawn_toolkit::base::signal::Signal;
use std::cell::RefCell;
#[cfg(any(test, feature = "native-audio"))]
use std::rc::Rc;
#[cfg(feature = "native-audio")]
use std::rc::Weak;
/// Initial rows by ID. Later additions append in PipeWire announcement order,
/// independent of the integer IDs the daemon recycles.
pub struct AudioModel {
    kind: Kind,
    rows: RefCell<Vec<AudioObject>>,
    registry: RefCell<Registry>,
    pub rows_changed: Signal<()>,
    pub data_changed: Signal<()>,
    pub default_node_changed: Signal<()>,
}
impl AudioModel {
    pub fn new(kind: Kind, r: &Registry) -> Self {
        Self {
            kind,
            rows: RefCell::new(r.by_kind(kind).cloned().collect()),
            registry: RefCell::new(r.clone()),
            rows_changed: Default::default(),
            data_changed: Default::default(),
            default_node_changed: Default::default(),
        }
    }
    pub fn rows(&self) -> Vec<AudioObject> {
        self.rows.borrow().clone()
    }
    pub fn default_node(&self) -> Option<AudioObject> {
        self.registry.borrow().default_node(self.kind).cloned()
    }
    pub fn update(&self, r: &Registry) {
        let key = |n: &AudioObject| (n.id, n.property("object.serial").to_owned());
        let previous = self.registry.replace(r.clone());
        let mut old = self.rows.take();
        let before: Vec<_> = old.iter().map(key).collect();
        let mut data = false;
        old.retain_mut(|n| {
            let Some(next) = r
                .objects
                .get(&n.id)
                .filter(|x| x.kind == self.kind && key(x) == key(n))
            else {
                return false;
            };
            data |= n != next
                || previous.ports(n) != r.ports(next)
                || previous.display_name(n) != r.display_name(next)
                || previous.cards.get(&n.id) != r.cards.get(&n.id)
                || previous.stream_device(n.id).map(|x| x.id)
                    != r.stream_device(n.id).map(|x| x.id);
            *n = next.clone();
            true
        });
        let mut retained: std::collections::HashSet<_> = old.iter().map(|n| n.id).collect();
        for id in r.arrivals.iter().chain(r.objects.keys()) {
            if let Some(n) = r.objects.get(id).filter(|n| n.kind == self.kind)
                && retained.insert(n.id)
            {
                old.push(n.clone())
            }
        }
        let changed = before != old.iter().map(key).collect::<Vec<_>>();
        self.rows.replace(old);
        if changed {
            self.rows_changed.emit(())
        }
        if data {
            self.data_changed.emit(())
        }
        if previous.default_node(self.kind).map(key) != r.default_node(self.kind).map(key) {
            self.default_node_changed.emit(())
        }
    }
}
#[cfg(feature = "native-audio")]
#[derive(Default)]
pub(super) struct Models(RefCell<Vec<Weak<AudioModel>>>);
#[cfg(feature = "native-audio")]
impl Models {
    pub(super) fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }
    pub(super) fn add(&self, k: Kind, r: &Registry) -> Rc<AudioModel> {
        let m = Rc::new(AudioModel::new(k, r));
        self.0.borrow_mut().push(Rc::downgrade(&m));
        m
    }
    pub(super) fn update(&self, r: &Registry) {
        let alive = {
            let mut weak = self.0.borrow_mut();
            weak.retain(|m| m.strong_count() > 0);
            weak.iter().filter_map(Weak::upgrade).collect::<Vec<_>>()
        };
        for m in alive {
            m.update(r)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    fn n(id: u32, kind: &str, serial: &str) -> AudioObject {
        AudioObject::from_registry(
            id,
            "Node",
            [
                ("node.name".into(), serial.into()),
                ("media.class".into(), kind.into()),
                ("object.serial".into(), serial.into()),
            ]
            .into(),
        )
        .unwrap()
    }
    #[test]
    fn discovery_and_models_filter_by_class_and_sort_initial_rows() {
        let mut r = Registry::default();
        for (id, k) in [(17, "Audio/Sink"), (4, "Audio/Source"), (11, "Audio/Sink")] {
            r.upsert(n(id, k, &id.to_string()));
        }
        let sinks = AudioModel::new(Kind::Sink, &r);
        assert_eq!(
            sinks.rows().iter().map(|o| o.id).collect::<Vec<_>>(),
            [11, 17]
        );
        assert_eq!(AudioModel::new(Kind::Source, &r).rows().len(), 1);
    }
    #[test]
    fn hotplug_defaults_external_data_and_reused_id_notify() {
        let mut r = Registry::default();
        r.upsert(n(10, "Audio/Sink", "first"));
        let sinks = AudioModel::new(Kind::Sink, &r);
        let counts: Rc<Cell<[u8; 3]>> = Default::default();
        let count = |i: usize| {
            let c = counts.clone();
            move |()| {
                let mut n = c.get();
                n[i] += 1;
                c.set(n)
            }
        };
        let _rows = sinks.rows_changed.connect(count(0));
        let _data = sinks.data_changed.connect(count(1));
        let _default = sinks.default_node_changed.connect(count(2));
        r.upsert(n(8, "Audio/Sink", "added"));
        r.upsert(n(3, "Audio/Sink", "later"));
        r.default_sink = "added".into();
        sinks.update(&r);
        assert_eq!(
            sinks.rows().iter().map(|o| o.id).collect::<Vec<_>>(),
            [10, 8, 3]
        );
        assert_eq!(sinks.default_node().unwrap().id, 8);
        r.objects.get_mut(&10).unwrap().muted = true;
        sinks.update(&r);
        r.remove_object(8);
        r.upsert(n(8, "Audio/Sink", "different"));
        sinks.update(&r);
        assert_eq!(
            sinks.rows().iter().map(|o| o.id).collect::<Vec<_>>(),
            [10, 3, 8]
        );
        assert!(sinks.default_node().is_none());
        assert_eq!(counts.get(), [2, 1, 2]);
    }
}

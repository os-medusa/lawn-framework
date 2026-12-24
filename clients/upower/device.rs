// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

use crate::delivery::{Registration, value};
use lawn_toolkit::base::{
    dbus::{Connection, Proxy, Reply, Slot},
    dbus_types::{Value, Variant, VariantMap},
    event_loop::EventLoop,
    signal::Signal,
};
use std::{
    cell::{Cell, Ref, RefCell},
    rc::Rc,
    time::Duration,
};
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct HistorySample {
    pub time: u32,
    pub value: f64,
    pub state: u32,
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum HistoryType {
    Rate,
    Charge,
}
pub fn integer_value(v: &Variant, fallback: i64) -> i64 {
    match &**v {
        Value::I32(v) => *v as i64,
        Value::U32(v) => *v as i64,
        Value::I64(v) => *v,
        Value::U64(v) => *v as i64,
        Value::I16(v) => *v as i64,
        Value::U16(v) => *v as i64,
        Value::U8(v) => *v as i64,
        Value::F64(v) => *v as i64,
        _ => fallback,
    }
}
pub struct Device {
    proxy: Proxy,
    dispatch: Registration<Self>,
    props: RefCell<VariantMap>,
    ready: Cell<bool>,
    watch: RefCell<Slot>,
    load: RefCell<Slot>,
    pub properties_changed: Signal<Rc<VariantMap>>,
    pub ready_changed: Signal<()>,
}
impl Device {
    pub fn new(ev: &EventLoop, path: &str, bus: Option<Connection>) -> Rc<Self> {
        let m = Rc::new_cyclic(|w| Self {
            proxy: Proxy::new(bus, super::SERVICE, path, "org.freedesktop.UPower.Device"),
            dispatch: Registration::new(ev, w.clone()),
            props: Default::default(),
            ready: Default::default(),
            watch: Default::default(),
            load: Default::default(),
            properties_changed: Default::default(),
            ready_changed: Default::default(),
        });
        let to = m.dispatch.address();
        *m.watch.borrow_mut() = async_io::block_on(
            m.proxy
                .on_properties_changed(move |values, _| to.post(move |m| m.merge(values))),
        )
        .unwrap_or_default();
        let to = m.dispatch.address();
        *m.load.borrow_mut() = m.proxy.get_all_async(move |r| {
            to.post(move |m| {
                if let Ok(values) = r {
                    m.merge(values)
                }
                if !m.ready.replace(true) {
                    m.ready_changed.emit(())
                }
            })
        });
        m
    }
    fn merge(&self, delta: VariantMap) {
        {
            let mut props = self.props.borrow_mut();
            for (k, v) in &delta {
                if let Ok(v) = v.try_clone() {
                    props.insert(k.clone(), v);
                }
            }
        }
        self.properties_changed.emit(Rc::new(delta));
    }
    pub fn path(&self) -> &str {
        self.proxy.path()
    }
    pub fn properties(&self) -> Ref<'_, VariantMap> {
        self.props.borrow()
    }
    pub fn is_ready(&self) -> bool {
        self.ready.get()
    }
    pub fn native_path(&self) -> String {
        value(&self.props.borrow(), "NativePath").unwrap_or_default()
    }
    pub fn charge_threshold_supported(&self) -> bool {
        value(&self.props.borrow(), "ChargeThresholdSupported").unwrap_or(false)
    }
    pub fn charge_threshold_enabled(&self) -> bool {
        value(&self.props.borrow(), "ChargeThresholdEnabled").unwrap_or(false)
    }
    pub fn charge_start_threshold(&self) -> i32 {
        self.props
            .borrow()
            .get("ChargeStartThreshold")
            .map_or(0, |v| integer_value(v, 0) as i32)
    }
    pub fn charge_end_threshold(&self) -> i32 {
        self.props
            .borrow()
            .get("ChargeEndThreshold")
            .map_or(0, |v| integer_value(v, 0) as i32)
    }
    pub async fn enable_charge_threshold(&self, enabled: bool) -> Reply<()> {
        let mut p = self.proxy.clone();
        p.set_interactive_authorization_allowed(true);
        p.set_timeout(Duration::from_secs(120));
        p.call("EnableChargeThreshold", &(enabled,)).await
    }
    pub async fn history(
        &self,
        kind: HistoryType,
        timespan: u32,
        resolution: u32,
    ) -> Option<Vec<HistorySample>> {
        let rows: Vec<(u32, f64, u32)> = self
            .proxy
            .call(
                "GetHistory",
                &(
                    match kind {
                        HistoryType::Rate => "rate",
                        HistoryType::Charge => "charge",
                    },
                    timespan,
                    resolution,
                ),
            )
            .await
            .ok()?;
        Some(
            rows.into_iter()
                .map(|(time, value, state)| HistorySample { time, value, state })
                .collect(),
        )
    }
}

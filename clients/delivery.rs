// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! Deliver D-Bus worker callbacks on the caller's Lawn event loop without sending
//! the toolkit's single-threaded signals or a user callback across threads.
use lawn_toolkit::base::{
    dbus_types::{Variant, VariantMap},
    event_loop::{EventLoop, LoopHandle},
};
use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::HashMap,
    marker::PhantomData,
    rc::{Rc, Weak},
};

thread_local! {
    static LOCALS: RefCell<HashMap<u64, Weak<dyn Any>>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const {Cell::new(0)};
}
pub(crate) struct Registration<T> {
    address: Address<T>,
    _local: PhantomData<Rc<T>>,
}
pub(crate) struct Address<T> {
    handle: LoopHandle,
    id: u64,
    _type: PhantomData<fn() -> T>,
}
impl<T> Clone for Address<T> {
    fn clone(&self) -> Self {
        Self {
            handle: self.handle.clone(),
            id: self.id,
            _type: PhantomData,
        }
    }
}
impl<T: 'static> Registration<T> {
    pub(crate) fn new(handle: &EventLoop, target: Weak<T>) -> Self {
        let id = NEXT.with(|next| {
            let id = next.get().checked_add(1).expect("client id exhaustion");
            next.set(id);
            id
        });
        LOCALS.with(|r| r.borrow_mut().insert(id, target));
        Self {
            address: Address {
                handle: handle.handle(),
                id,
                _type: PhantomData,
            },
            _local: PhantomData,
        }
    }
    pub(crate) fn address(&self) -> Address<T> {
        self.address.clone()
    }
}
impl<T> Drop for Registration<T> {
    fn drop(&mut self) {
        let _ = LOCALS.try_with(|r| r.borrow_mut().remove(&self.address.id));
    }
}
impl<T: 'static> Address<T> {
    pub(crate) fn post(&self, f: impl FnOnce(&T) + Send + 'static) {
        let id = self.id;
        self.handle.post(move |_| {
            let target = LOCALS.with(|r| r.borrow().get(&id).and_then(Weak::upgrade));
            if let Some(target) = target.and_then(|obj| obj.downcast::<T>().ok()) {
                f(&target);
            }
        });
    }
}
pub(crate) fn value<T: TryFrom<Variant>>(map: &VariantMap, key: &str) -> Option<T> {
    T::try_from(map.get(key)?.try_clone().ok()?).ok()
}
pub(crate) fn string_variant(s: &str) -> Variant {
    lawn_toolkit::base::dbus::zvariant::Str::from(s.to_owned()).into()
}

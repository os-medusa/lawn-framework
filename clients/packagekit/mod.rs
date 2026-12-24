// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! PackageKit transactions and models. Reading a getter never contacts the bus.
//! Construct on the UI event loop; neither constructing a model nor probing
//! availability starts a transaction.
mod installer;
mod transaction;
mod updates;
pub use installer::*;
use lawn_toolkit::base::{
    dbus::{Connection, Proxy},
    event_loop::EventLoop,
    signal::Subscription,
};
use std::{cell::RefCell, rc::Rc};
pub use transaction::*;
pub use updates::*;
pub const SERVICE: &str = "org.freedesktop.PackageKit";
pub const PATH: &str = "/org/freedesktop/PackageKit";
pub const INTERFACE: &str = "org.freedesktop.PackageKit.Transaction";
struct Active {
    tx: Rc<Transaction>,
    _subs: Vec<Subscription>,
}
type Current = RefCell<Option<Active>>;
fn current(cell: &Current) -> Option<Rc<Transaction>> {
    cell.borrow().as_ref().map(|a| a.tx.clone())
}
fn new_tx(ev: &Rc<EventLoop>, bus: &Option<Connection>, interactive: bool) -> Rc<Transaction> {
    Transaction::new(ev, bus.clone(), interactive)
}

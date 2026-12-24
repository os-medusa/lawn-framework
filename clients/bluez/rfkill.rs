// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Linux rfkill event ABI v1: index, type, operation, software and hardware block.
use super::*;
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
};
#[derive(Default)]
struct Switches(BTreeMap<u32, (bool, bool)>);
impl Switches {
    fn event(&mut self, b: [u8; 8]) {
        let idx = u32::from_ne_bytes(b[..4].try_into().unwrap());
        if b[5] == 1 {
            self.0.remove(&idx);
        } else if b[4] == 2 {
            self.0.insert(idx, (b[6] != 0, b[7] != 0));
        }
    }
    fn hardware(&self) -> bool {
        self.0.values().any(|(_, h)| *h)
    }
}
pub(super) struct Rfkill {
    ev: Weak<EventLoop>,
    watch: Cell<u64>,
    fd: File,
    switches: RefCell<Switches>,
}
impl Rfkill {
    pub fn open(ev: &Rc<EventLoop>, m: Weak<Manager>) -> io::Result<Rc<Self>> {
        let fd = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open("/dev/rfkill")?;
        let r = Rc::new(Self {
            ev: Rc::downgrade(ev),
            watch: 0.into(),
            fd,
            switches: Default::default(),
        });
        let w = Rc::downgrade(&r);
        let id = ev.watch(&r.fd, libc::EPOLLIN as u32, move |_, _| {
            if let Some(r) = w.upgrade() {
                r.read();
                if let Some(m) = m.upgrade() {
                    m.changed()
                }
            }
        })?;
        r.watch.set(id);
        r.read();
        Ok(r)
    }
    fn read(&self) {
        let mut buf = [0u8; 8];
        while let Ok(n) = (&self.fd).read(&mut buf) {
            if n != 8 {
                break;
            }
            self.switches.borrow_mut().event(buf)
        }
    }
    pub fn hardware(&self) -> bool {
        self.switches.borrow().hardware()
    }
    pub fn unblock(&self) -> io::Result<()> {
        if self.switches.borrow().0.values().any(|(s, _)| *s) {
            let mut f = OpenOptions::new().write(true).open("/dev/rfkill")?;
            let n = f.write(&[0, 0, 0, 0, 2, 3, 0, 0])?;
            if n != 8 {
                return Err(io::ErrorKind::WriteZero.into());
            }
        }
        Ok(())
    }
}
impl Drop for Rfkill {
    fn drop(&mut self) {
        if self.watch.get() != 0
            && let Some(e) = self.ev.upgrade()
        {
            e.unwatch(self.watch.get());
        }
    }
}
#[test]
fn rfkill_abi_fixture() {
    let mut s = Switches::default();
    s.event([1, 0, 0, 0, 2, 0, 1, 1]);
    assert!(s.hardware());
    s.event([8, 0, 0, 0, 1, 0, 0, 1]);
    s.event([1, 0, 0, 0, 2, 1, 0, 0]);
    assert!(!s.hardware())
}

// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

#![allow(dead_code)]
use lawn_toolkit::base::{
    dbus::{Connection, Interface},
    event_loop::EventLoop,
};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
pub struct Bus {
    child: Child,
    _dir: tempfile::TempDir,
    pub address: String,
}
impl Bus {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("bus.conf");
        // No service directories or activation helpers: only explicitly registered fakes can run.
        std::fs::write(&cfg,format!(r#"<busconfig><type>session</type><listen>unix:path={}/bus</listen><auth>EXTERNAL</auth><policy context="default"><allow user="*"/><allow own="*"/><allow send_destination="*"/><allow receive_sender="*"/></policy></busconfig>"#,dir.path().display())).unwrap();
        let mut child = Command::new("dbus-daemon")
            .arg("--nofork")
            .arg("--nopidfile")
            .arg("--print-address=1")
            .arg(format!("--config-file={}", cfg.display()))
            .stdout(Stdio::piped())
            .spawn()
            .expect("install dbus-daemon to run private-bus tests");
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        assert!(address.starts_with("unix:path="));
        Self {
            child,
            _dir: dir,
            address: address.trim().into(),
        }
    }
    pub fn connect(&self) -> Connection {
        async_io::block_on(Connection::address(&self.address)).unwrap()
    }
    pub fn serve(&self, path: &str, service: &str, iface: impl Interface) -> Connection {
        let c = self.connect();
        async_io::block_on(async {
            assert!(c.native().object_server().at(path, iface).await.unwrap());
            assert!(c.request_name(service).await.unwrap())
        });
        c
    }
}
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
pub fn pump(ev: &EventLoop, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline, "client condition timed out");
        ev.dispatch().unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub mod peer;

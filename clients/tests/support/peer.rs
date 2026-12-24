// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! A two-peer zbus transport that needs no listener or filesystem socket.
//! Opt in for the single-service fixtures only; ownership/restart tests still
//! use the real private bus. No desktop or system services are contacted.
use super::{Bus, Connection, Interface};
use zbus::Guid;
use zbus::connection::{Builder, socket::Channel};
struct Owner;
#[zbus::interface(name = "org.freedesktop.DBus")]
impl Owner {
    fn get_name_owner(&self, _name: &str) -> &str {
        "org.freedesktop.DBus"
    }
}
pub enum ServiceBus {
    Daemon(Bus),
    Peer {
        client: Connection,
        server: Connection,
    },
}
impl ServiceBus {
    pub fn new() -> Self {
        if std::env::var("LAWN_TEST_PEER").as_deref() != Ok("1") {
            return Self::Daemon(Bus::new());
        }
        async_io::block_on(async {
            let (a, b) = Channel::pair();
            let guid = Guid::generate();
            // Accept all calls on this two-party connection. With no zbus names
            // registered, dispatch still verifies the path, interface and signature.
            let s = Builder::authenticated_socket(a, guid.clone())
                .unwrap()
                .p2p()
                .unique_name("org.freedesktop.DBus")
                .unwrap()
                .serve_at("/org/freedesktop/DBus", Owner)
                .unwrap()
                .build()
                .await
                .unwrap();
            let c = Builder::authenticated_socket(b, guid)
                .unwrap()
                .p2p()
                .unique_name(":1.11")
                .unwrap()
                .build()
                .await
                .unwrap();
            Self::Peer {
                client: Connection::from_native(c),
                server: Connection::from_native(s),
            }
        })
    }
    pub fn connect(&self) -> Connection {
        match self {
            Self::Daemon(b) => b.connect(),
            Self::Peer { client, .. } => client.clone(),
        }
    }
    pub fn serve(&self, path: &str, name: &str, iface: impl Interface) -> Connection {
        match self {
            Self::Daemon(b) => b.serve(path, name, iface),
            Self::Peer { server, .. } => {
                assert!(
                    async_io::block_on(server.native().object_server().at(path, iface)).unwrap()
                );
                server.clone()
            }
        }
    }
    pub fn add_alias(&self, server: &Connection, name: &str) {
        if matches!(self, Self::Daemon(_)) {
            assert!(async_io::block_on(server.request_name(name)).unwrap());
        }
    }
}

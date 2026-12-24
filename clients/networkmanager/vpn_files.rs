// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Explicit import/export. The native WireGuard path never evaluates wg-quick hooks.
//! Other plugins live in nmcli, not on NetworkManager's D-Bus interface.
use super::{translation::tr, vpn::Plugins, *};
use lawn_toolkit::base::{dbus::Error, event_loop::EventLoop, file, process::Process, uuid::Uuid};
use std::{
    cell::Cell,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    rc::Rc,
};
fn failed(msg: impl Into<String>) -> Error {
    Error {
        name: "org.freedesktop.NetworkManager.Error.Failed".into(),
        message: msg.into(),
    }
}
fn ioe(e: io::Error) -> Error {
    failed(e.to_string())
}
/// By requiring a bus address we never route an injected client's nmcli operation
/// to the ambient system daemon. Pass the same address as the Client connection.
pub struct Nmcli<'a> {
    system_bus_address: &'a str,
    #[cfg(test)]
    fixture: Option<&'a Path>,
}
struct Output {
    success: bool,
    output: Vec<u8>,
    error: Vec<u8>,
}
async fn worker<T: Send + 'static>(job: impl FnOnce() -> Reply<T> + Send + 'static) -> Reply<T> {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("lawn-vpn-file".into())
        .spawn(move || {
            let _ = tx.send_blocking(job());
        })
        .map_err(ioe)?;
    rx.recv()
        .await
        .map_err(|_| failed("The VPN file operation did not finish."))?
}
impl<'a> Nmcli<'a> {
    pub fn new(system_bus_address: &'a str) -> Self {
        Self {
            system_bus_address,
            #[cfg(test)]
            fixture: None,
        }
    }
    #[cfg(test)]
    pub(super) fn fixture(system_bus_address: &'a str, program: &'a Path) -> Self {
        Self {
            system_bus_address,
            fixture: Some(program),
        }
    }
    async fn run(&self, args: Vec<OsString>) -> Reply<Output> {
        let address = self.system_bus_address.to_owned();
        if address.is_empty() {
            return Err(failed(
                "An explicit NetworkManager bus address is required.",
            ));
        }
        let program = OsString::from("nmcli");
        #[cfg(test)]
        let program = self
            .fixture
            .map(|p| p.as_os_str().to_owned())
            .unwrap_or(program);
        worker(move || {
            let ev = EventLoop::new().map_err(ioe)?;
            let p = Process::new(&ev);
            let mut env = std::env::vars_os()
                .filter(|(k, _)| k != "DBUS_SYSTEM_BUS_ADDRESS")
                .collect::<Vec<_>>();
            env.push(("DBUS_SYSTEM_BUS_ADDRESS".into(), address.into()));
            p.set_environment(env);
            let succeeded = Rc::new(Cell::new(false));
            let capture = succeeded.clone();
            p.on_finished(move |_, code, signal| capture.set(!signal && code == 0));
            p.start(&program, &args).map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    failed(tr(if args.get(1).is_some_and(|s| s == "export") {
                        "nmcli, which writes VPN files, is not installed."
                    } else {
                        "nmcli, which reads VPN files, is not installed."
                    }))
                } else {
                    ioe(e)
                }
            })?;
            if !p.wait_for_finished(Duration::from_secs(120)).map_err(ioe)? {
                p.kill();
                return Err(failed("nmcli timed out."));
            }
            Ok(Output {
                success: succeeded.get(),
                output: p.standard_output(),
                error: p.standard_error(),
            })
        })
        .await
    }
}
fn plugins_in_order(plugins: &Plugins, path: &Path) -> Vec<String> {
    let mut kinds = Vec::new();
    for p in &plugins.0 {
        if !kinds.contains(&p.name) {
            kinds.push(p.name.clone());
        }
    }
    let ext = path
        .extension()
        .and_then(OsStr::to_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let likely = match ext.as_str() {
        "ovpn" | "conf" => "openvpn",
        "pcf" => "vpnc",
        _ => "",
    };
    if let Some(i) = kinds.iter().position(|k| k == likely) {
        let s = kinds.remove(i);
        kinds.insert(0, s);
    }
    kinds
}
fn dir(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}
fn store(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut t = file::temporary_file(dir(path), ".lawn-vpn-")?;
    t.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    t.write_all(data)?;
    t.as_file().sync_all()?;
    t.persist(path).map_err(|e| e.error)?;
    Ok(())
}
fn uuid_output(out: &[u8]) -> Option<String> {
    out.windows(36).find_map(|v| {
        std::str::from_utf8(v)
            .ok()
            .filter(|s| s.is_ascii())
            .and_then(Uuid::parse)
            .map(|u| u.to_string())
    })
}
pub enum Imported {
    WireGuard(OwnedObjectPath),
    Plugin { uuid: Option<String> },
}
impl Client {
    /// Only a user-selected regular file is read. Unknown or large formats are left to the installed plugin.
    pub async fn import_vpn_file(
        &self,
        file: &Path,
        user: &str,
        plugins: &Plugins,
        cli: &Nmcli<'_>,
    ) -> Reply<Imported> {
        let p = file.to_owned();
        let body = worker(move || {
            use std::os::unix::fs::OpenOptionsExt;
            let f = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&p)
                .map_err(ioe)?;
            let md = f.metadata().map_err(ioe)?;
            if !md.is_file() {
                return Err(failed("The selected VPN file must be a regular file."));
            }
            if md.len() >= 1 << 20 {
                return Ok(None);
            }
            let mut data = Vec::new();
            f.take(1 << 20).read_to_end(&mut data).map_err(ioe)?;
            Ok(String::from_utf8(data)
                .ok()
                .filter(|s| wireguard::is_config(s)))
        })
        .await?;
        if let Some(s) = body {
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            let profile = wireguard::import(&s, &name).map_err(failed)?;
            return self
                .add_private_vpn(profile, user)
                .await
                .map(Imported::WireGuard);
        }
        let kinds = plugins_in_order(plugins, file);
        if kinds.is_empty() {
            return Err(failed(tr(
                "No VPN plugin can read this file. Install the one for your VPN, for example network-manager-openvpn for OpenVPN.",
            )));
        }
        let mut message = String::new();
        for k in kinds {
            let mut args = ["connection", "import", "type", &k, "file"]
                .map(OsString::from)
                .to_vec();
            args.push(file.as_os_str().to_os_string());
            let r = cli.run(args).await?;
            if r.success {
                return Ok(Imported::Plugin {
                    uuid: uuid_output(&r.output),
                });
            }
            let e = String::from_utf8_lossy(&r.error);
            if !e.trim().is_empty() {
                message = e.trim().to_owned();
            }
        }
        Err(failed(if message.is_empty() {
            tr("This file isn't a VPN configuration this system can read.")
        } else {
            message
        }))
    }
    pub async fn export_vpn_file(
        &self,
        p: &OwnedObjectPath,
        output: &Path,
        cli: &Nmcli<'_>,
    ) -> Reply<()> {
        let mut s = self.settings(p).await?;
        let info = s
            .get("connection")
            .ok_or_else(|| failed("Missing connection settings."))?;
        if get::<String>(info.get("type")).as_deref() == Some("wireguard") {
            let private: Settings = self
                .proxy(p.as_str(), CONNECTION, true)
                .call("GetSecrets", &("wireguard",))
                .await?;
            let g = private.get("wireguard").ok_or_else(|| {
                failed(tr(
                    "The private key can't be read, so the file would be incomplete.",
                ))
            })?;
            let key = g.get("private-key").ok_or_else(|| {
                failed(tr(
                    "The private key can't be read, so the file would be incomplete.",
                ))
            })?;
            let d = s.entry("wireguard".into()).or_default();
            d.insert("private-key".into(), key.clone());
            if let Some(peers) = g.get("peers") {
                d.insert("peers".into(), peers.clone());
            }
            let text = wireguard::export(&s).map_err(failed)?;
            let path = output.to_owned();
            return worker(move || store(&path, text.as_bytes()).map_err(ioe)).await;
        }
        if get::<String>(info.get("type")).as_deref() != Some("vpn") {
            return Err(failed("This profile is not a VPN."));
        }
        let uuid = get::<String>(info.get("uuid"))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| failed("Missing VPN UUID."))?;
        let work = file::temporary_directory(dir(output), ".lawn-vpn-").map_err(ioe)?;
        let target = work.path().join(
            output
                .file_name()
                .ok_or_else(|| failed("Missing output file name."))?,
        );
        let mut args = ["connection", "export", "uuid", &uuid]
            .map(OsString::from)
            .to_vec();
        args.push(target.as_os_str().to_os_string());
        let r = cli.run(args).await?;
        if !r.success {
            let msg = String::from_utf8_lossy(&r.error);
            return Err(failed(if msg.trim().is_empty() {
                tr("The VPN couldn't be written to a file.")
            } else {
                msg.trim().to_owned()
            }));
        }
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).map_err(ioe)?;
        fs::rename(target, output).map_err(ioe)?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plugin_order_uuid_and_private_atomic_export() {
        let mk = |s: &str| vpn::Plugin {
            name: s.into(),
            services: vec![],
        };
        let p = Plugins(vec![mk("vpnc"), mk("openvpn"), mk("vpnc")]);
        assert_eq!(
            plugins_in_order(&p, Path::new("config.OvPn")),
            ["openvpn", "vpnc"]
        );
        assert_eq!(
            plugins_in_order(&p, Path::new("a.pcf")),
            ["vpnc", "openvpn"]
        );
        let u = "12345678-1234-4134-8a34-123456789abc";
        assert_eq!(
            uuid_output(format!("Added ({u})").as_bytes()).as_deref(),
            Some(u)
        );
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("named.conf");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        store(&path, b"fixture").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(fs::read(path).unwrap(), b"fixture");
    }
}

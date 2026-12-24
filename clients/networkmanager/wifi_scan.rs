// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Read-only Linux nl80211 cached BSS dump (GET_SCAN, never TRIGGER_SCAN).
use super::wifi::{Standard, standard};
use std::{
    collections::BTreeMap,
    ffi::CString,
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    time::{Duration, Instant},
};
type Map = BTreeMap<String, Standard>;
const CTRL: u16 = 16;
const GET_FAMILY: u8 = 3;
const GET_SCAN: u8 = 32;
// Stable uapi constants from linux/genetlink.h and linux/nl80211.h.
const FAMILY_NAME: u16 = 2;
const FAMILY_ID: u16 = 1;
const IFINDEX: u16 = 3;
const BSS: u16 = 47;
fn u16n(v: &[u8]) -> Option<u16> {
    Some(u16::from_ne_bytes(v.get(..2)?.try_into().ok()?))
}
fn u32n(v: &[u8]) -> Option<u32> {
    Some(u32::from_ne_bytes(v.get(..4)?.try_into().ok()?))
}
fn align(n: usize) -> usize {
    (n + 3) & !3
}
fn attrs(mut buf: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    std::iter::from_fn(move || {
        let len = usize::from(u16n(buf)?);
        let ty = u16n(buf.get(2..)?)? & 0x3fff;
        let data = buf.get(4..len)?;
        buf = buf.get(align(len)..).unwrap_or_default();
        Some((ty, data))
    })
}
fn messages(mut buf: &[u8]) -> impl Iterator<Item = (u16, u32, &[u8])> {
    std::iter::from_fn(move || {
        let len = u32n(buf)? as usize;
        let ty = u16n(buf.get(4..)?)?;
        let seq = u32n(buf.get(8..)?)?;
        let data = buf.get(16..len)?;
        buf = buf.get(align(len)..).unwrap_or_default();
        Some((ty, seq, data))
    })
}
fn bss(payload: &[u8], map: &mut Map) {
    for (_, nested) in attrs(payload).filter(|(t, _)| *t == BSS) {
        let (mut mac, mut freq, mut ies, mut beacon) = (None, 0, &[][..], &[][..]);
        for (k, d) in attrs(nested) {
            match k {
                1 if d.len() == 6 => mac = Some(d),
                2 => freq = u32n(d).unwrap_or(0),
                6 => ies = d,
                11 => beacon = d,
                _ => {}
            }
        }
        let Some(mac) = mac else { continue };
        let std = standard(ies, freq).max(standard(beacon, freq));
        if std != Standard::Unknown {
            let k = mac
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(":");
            map.entry(k)
                .and_modify(|s| *s = (*s).max(std))
                .or_insert(std);
        }
    }
}
fn request(
    family: u16,
    cmd: u8,
    flags: u16,
    seq: u32,
    version: u8,
    typ: u16,
    data: &[u8],
) -> Vec<u8> {
    let n = 4 + data.len();
    let len = 20 + align(n);
    let mut v = vec![0; len];
    v[..4].copy_from_slice(&(len as u32).to_ne_bytes());
    v[4..6].copy_from_slice(&family.to_ne_bytes());
    v[6..8].copy_from_slice(&flags.to_ne_bytes());
    v[8..12].copy_from_slice(&seq.to_ne_bytes());
    v[16] = cmd;
    v[17] = version;
    v[20..22].copy_from_slice(&(n as u16).to_ne_bytes());
    v[22..24].copy_from_slice(&typ.to_ne_bytes());
    v[24..24 + data.len()].copy_from_slice(data);
    v
}
fn sock() -> io::Result<OwnedFd> {
    // SAFETY: socket has no pointer arguments, and failure is checked before transfer of ownership.
    let raw = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_GENERIC,
        )
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let timeout = libc::timeval {
        tv_sec: 0,
        tv_usec: 200000,
    };
    // SAFETY: zero initializes a valid sockaddr_nl; every pointer below references a live object of the size supplied.
    unsafe {
        let mut addr: libc::sockaddr_nl = std::mem::zeroed();
        addr.nl_family = libc::AF_NETLINK as _;
        if libc::setsockopt(
            raw,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&timeout as *const libc::timeval).cast(),
            std::mem::size_of_val(&timeout) as _,
        ) < 0
            || libc::bind(
                raw,
                (&addr as *const libc::sockaddr_nl).cast(),
                std::mem::size_of_val(&addr) as _,
            ) < 0
        {
            return Err(io::Error::last_os_error());
        }
        // Connect only to the kernel (pid 0, no multicast groups).
        if libc::connect(
            raw,
            (&addr as *const libc::sockaddr_nl).cast(),
            std::mem::size_of_val(&addr) as _,
        ) < 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(fd)
}
fn send(fd: &OwnedFd, bytes: &[u8]) -> io::Result<()> {
    // SAFETY: this slice stays live for the duration of send.
    let n = unsafe { libc::send(fd.as_raw_fd(), bytes.as_ptr().cast(), bytes.len(), 0) };
    if n < 0 {
        Err(io::Error::last_os_error())
    } else if n as usize != bytes.len() {
        Err(io::ErrorKind::WriteZero.into())
    } else {
        Ok(())
    }
}
fn recv<'a>(fd: &OwnedFd, buf: &'a mut [u8]) -> io::Result<&'a [u8]> {
    // SAFETY: exclusive output slice is valid; MSG_TRUNC reports actual datagram length, checked below.
    let n = unsafe {
        libc::recv(
            fd.as_raw_fd(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            libc::MSG_TRUNC,
        )
    };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    buf.get(..n as usize)
        .ok_or(io::ErrorKind::InvalidData.into())
}
/// This bounded read is synchronous; call off the UI thread. Failure to read hardware
/// metadata need not prevent showing the network itself.
pub fn cached_standards(interface: &str) -> io::Result<BTreeMap<String, Standard>> {
    let name = CString::new(interface)?;
    let idx = unsafe { libc::if_nametoindex(name.as_ptr()) };
    if idx == 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = sock()?;
    let mut buf = vec![0; 65536];
    send(
        &fd,
        &request(CTRL, GET_FAMILY, 1, 1, 1, FAMILY_NAME, b"nl80211\0"),
    )?;
    let family = messages(recv(&fd, &mut buf)?)
        .filter(|(t, n, _)| *t == CTRL && *n == 1)
        .filter_map(|(_, _, d)| d.get(4..))
        .flat_map(attrs)
        .find_map(|(t, v)| if t == FAMILY_ID { u16n(v) } else { None })
        .ok_or(io::ErrorKind::NotFound)?;
    send(
        &fd,
        &request(family, GET_SCAN, 0x301, 2, 0, IFINDEX, &idx.to_ne_bytes()),
    )?;
    let start = Instant::now();
    let mut result = Map::new();
    while start.elapsed() < Duration::from_secs(1) {
        for (t, seq, d) in messages(recv(&fd, &mut buf)?) {
            if seq != 2 {
                continue;
            }
            if t == 3 {
                return Ok(result);
            }
            if t == 2 {
                let errno = u32n(d).unwrap_or(0) as i32;
                if errno < 0 {
                    return Err(io::Error::from_raw_os_error(errno.saturating_neg()));
                }
                continue;
            }
            if t == family
                && let Some(b) = d.get(4..)
            {
                bss(b, &mut result);
            }
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn attr(ty: u16, v: &[u8]) -> Vec<u8> {
        let n = v.len() + 4;
        let mut data = vec![0; align(n)];
        data[..2].copy_from_slice(&(n as u16).to_ne_bytes());
        data[2..4].copy_from_slice(&ty.to_ne_bytes());
        data[4..n].copy_from_slice(v);
        data
    }
    #[test]
    fn nested_scan_and_beacon_ies_never_trigger_a_scan() {
        let raw = [
            attr(1, &[2, 0, 0, 0, 0, 7]),
            attr(2, &5975u32.to_ne_bytes()),
            attr(6, &[255, 1, 35]),
            attr(11, &[255, 1, 108]),
        ]
        .concat();
        let mut m = Map::new();
        bss(&attr(BSS | 0x8000, &raw), &mut m);
        assert_eq!(m["02:00:00:00:00:07"], Standard::Wifi7);
        let d = request(77, GET_SCAN, 0x301, 2, 0, IFINDEX, &7u32.to_ne_bytes());
        let (t, seq, genl) = messages(&d).next().unwrap();
        assert_eq!((t, seq, genl[0]), (77, 2, 32));
        assert_eq!(
            attrs(&genl[4..]).next().unwrap(),
            (IFINDEX, 7u32.to_ne_bytes().as_slice())
        );
        assert!(attrs(&[1, 0, 1, 0]).next().is_none());
    }
}

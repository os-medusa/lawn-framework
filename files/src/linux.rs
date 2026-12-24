// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Owned directory handles pin traversal to an opened directory, including after rename.
use crate::url::{errno, valid_name};
use std::{
    ffi::{CString, OsStr},
    fs::{self, File, OpenOptions},
    io,
    os::{
        fd::AsRawFd,
        unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    },
    path::{Path, PathBuf},
};
pub(crate) fn cstr(s: &OsStr) -> io::Result<CString> {
    CString::new(s.as_bytes()).map_err(|_| errno(libc::EINVAL))
}
pub(crate) fn dir(p: &Path, nofollow: bool) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | if nofollow { libc::O_NOFOLLOW } else { 0 })
        .open(p)
}
pub(crate) fn fdpath(dir: &File) -> PathBuf {
    format!("/proc/self/fd/{}", dir.as_raw_fd()).into()
}
pub(crate) fn parent(p: &Path) -> io::Result<(File, &OsStr)> {
    let b = p.as_os_str().as_bytes();
    let n = OsStr::from_bytes(b.rsplit(|&c| c == b'/').next().unwrap_or_default());
    valid_name(n)?;
    let len = b.len() - n.as_bytes().len();
    let par = if len == 0 {
        Path::new(".")
    } else {
        Path::new(OsStr::from_bytes(&b[..len]))
    };
    Ok((dir(par, false)?, n))
}
pub(crate) fn names(fd: &File) -> io::Result<Vec<std::ffi::OsString>> {
    fs::read_dir(fdpath(fd))?
        .map(|x| x.map(|e| e.file_name()))
        .collect()
}
pub(crate) fn mount_root(fd: &File) -> io::Result<bool> {
    let mut stat = std::mem::MaybeUninit::<libc::statx>::uninit();
    let ret = unsafe {
        libc::statx(
            fd.as_raw_fd(),
            c"".as_ptr(),
            libc::AT_EMPTY_PATH | libc::AT_NO_AUTOMOUNT,
            0,
            stat.as_mut_ptr(),
        )
    };
    if ret < 0 {
        return Err(io::Error::last_os_error());
    }
    let st = unsafe { stat.assume_init() };
    if st.stx_attributes_mask & (libc::STATX_ATTR_MOUNT_ROOT as u64) == 0 {
        return Err(errno(libc::ENOTSUP));
    }
    Ok(st.stx_attributes & (libc::STATX_ATTR_MOUNT_ROOT as u64) != 0)
}
pub(crate) fn kernel_fs(fd: &File) -> io::Result<bool> {
    let mut fs = std::mem::MaybeUninit::uninit();
    if unsafe { libc::fstatfs(fd.as_raw_fd(), fs.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(matches!(
        unsafe { fs.assume_init() }.f_type as u64,
        0x9fa0
            | 0x62656572
            | 0x1cd1
            | 0x27e0eb
            | 0x63677270
            | 0x64626720
            | 0x74726163
            | 0x73636673
            | 0xcafe4a11
            | 0x6165676c
    ))
}
pub(crate) fn rename(from: &Path, to: &Path, flags: u32) -> io::Result<()> {
    let from = cstr(from.as_os_str())?;
    let to = cstr(to.as_os_str())?;
    let r = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            flags,
        )
    };
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

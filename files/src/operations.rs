// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use crate::{
    applications_folder::{ApplicationsFolder, HelperError},
    linux::*,
    url::errno,
};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs::{self, DirBuilder, File, Metadata, OpenOptions},
    io,
    os::{
        fd::AsRawFd,
        unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
        },
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConflictPolicy {
    Fail,
    Skip,
    KeepBoth,
    Replace,
    Ask,
}
pub type Resolver<'a> = dyn Fn(&Path, &Path) -> ConflictPolicy + 'a;
#[derive(Default)]
pub struct OperationContext<'a> {
    pub canceled: Arc<AtomicBool>,
    pub authorize: Option<&'a dyn Fn(&Path) -> bool>,
    pub authorized: bool,
    pub applications_folder: Option<&'a ApplicationsFolder>,
    pub current_item: Option<&'a dyn Fn(&Path)>,
    pub progress: Option<&'a dyn Fn(u64, u64)>,
    pub conflict: Option<&'a Resolver<'a>>,
    pub bytes: u64,
    pub files: u64,
    pub allocated: u64,
    pub merged: bool,
}
impl OperationContext<'_> {
    pub fn checkpoint(&self, p: Option<&Path>) -> io::Result<()> {
        if !self.canceled.load(Ordering::Acquire)
            && let (Some(f), Some(p)) = (self.current_item, p)
        {
            f(p)
        }
        if self.canceled.load(Ordering::Acquire) {
            return Err(errno(libc::ECANCELED));
        }
        Ok(())
    }
    pub fn advance(&mut self, bytes: u64) {
        self.bytes += bytes;
        if let Some(f) = self.progress {
            f(self.bytes, self.files)
        }
    }
    pub fn cancel(&self) {
        self.canceled.store(true, Ordering::Release)
    }
    fn resolve(&self, p: ConflictPolicy, s: &Path, d: &Path) -> io::Result<ConflictPolicy> {
        let p = if p == ConflictPolicy::Ask {
            self.conflict.map_or(ConflictPolicy::Fail, |f| f(s, d))
        } else {
            p
        };
        self.checkpoint(Some(d))?;
        Ok(p)
    }
}
fn same(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev() && a.ino() == b.ino()
}
fn unchanged(path: &Path, expected: &Metadata) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| fingerprint(&m) == fingerprint(expected)) {
        Ok(())
    } else {
        Err(errno(libc::ESTALE))
    }
}
fn stamp(f: &File, m: &Metadata) -> io::Result<()> {
    f.set_permissions(fs::Permissions::from_mode(m.mode() & 0o777))?;
    let times = [
        libc::timespec {
            tv_sec: m.atime(),
            tv_nsec: m.atime_nsec(),
        },
        libc::timespec {
            tv_sec: m.mtime(),
            tv_nsec: m.mtime_nsec(),
        },
    ];
    if unsafe { libc::futimens(f.as_raw_fd(), times.as_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
fn copy_node(s: &Path, d: &Path, display: &Path, c: &mut OperationContext<'_>) -> io::Result<()> {
    c.checkpoint(Some(display))?;
    let m = fs::symlink_metadata(s)?;
    if m.is_symlink() {
        symlink(fs::read_link(s)?, d)?
    } else if m.is_dir() {
        let f = dir(s, true)?;
        if !same(&m, &f.metadata()?) {
            return Err(errno(libc::ESTALE));
        }
        DirBuilder::new().mode(0o700).create(d)?;
        let o = dir(d, true)?;
        for n in names(&f)? {
            copy_node(
                &fdpath(&f).join(&n),
                &fdpath(&o).join(&n),
                &display.join(n),
                c,
            )?
        }
        stamp(&o, &m)?
    } else if m.is_file() {
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(s)?;
        let meta = f.metadata()?;
        if !meta.is_file() || !same(&meta, &m) {
            return Err(errno(libc::ESTALE));
        }
        let out = OpenOptions::new()
            .write(true)
            .mode(0o600)
            .create_new(true)
            .open(d)?;
        write_regular(&f, &out, &meta, display, c)?;
    } else {
        return Err(errno(libc::ENOTSUP));
    }
    c.files += 1;
    Ok(())
}
fn write_regular(
    f: &File,
    out: &File,
    meta: &Metadata,
    display: &Path,
    c: &mut OperationContext<'_>,
) -> io::Result<()> {
    let n = meta.len();
    if n > 0
        && unsafe { libc::ioctl(out.as_raw_fd(), 0x40049409 as libc::c_ulong, f.as_raw_fd()) } == 0
    {
        c.advance(n)
    } else {
        let mut at = 0;
        let mut sparse = true;
        let mut buf = vec![0; 131072];
        while at < n {
            let mut end = n;
            if sparse {
                let seek = |at, whence| {
                    let v = unsafe { libc::lseek(f.as_raw_fd(), at as libc::off_t, whence) };
                    if v < 0 {
                        Err(io::Error::last_os_error())
                    } else {
                        Ok(v as u64)
                    }
                };
                match seek(at, libc::SEEK_DATA) {
                    Err(e) if e.raw_os_error() == Some(libc::ENXIO) => {
                        c.advance(n - at);
                        break;
                    }
                    Err(e)
                        if matches!(
                            e.raw_os_error(),
                            Some(libc::EINVAL) | Some(libc::EOPNOTSUPP)
                        ) =>
                    {
                        sparse = false
                    }
                    Err(e) => return Err(e),
                    Ok(next) => {
                        if next < at || next > n {
                            return Err(errno(libc::ESTALE));
                        }
                        c.advance(next - at);
                        at = next;
                        if at == n {
                            break;
                        }
                        end = seek(at, libc::SEEK_HOLE)?.min(n);
                        if end <= at {
                            return Err(errno(libc::ESTALE));
                        }
                    }
                }
            }
            while at < end {
                c.checkpoint(Some(display))?;
                let len = (end - at).min(buf.len() as u64) as usize;
                let r = f.read_at(&mut buf[..len], at)?;
                if r == 0 {
                    return Err(errno(libc::ESTALE));
                }
                out.write_all_at(&buf[..r], at)?;
                at += r as u64;
                c.advance(r as u64);
            }
        }
        out.set_len(n)?
    }
    let end = f.metadata()?;
    if end.size() != meta.size()
        || end.mtime() != meta.mtime()
        || end.mtime_nsec() != meta.mtime_nsec()
        || end.ctime() != meta.ctime()
        || end.ctime_nsec() != meta.ctime_nsec()
    {
        return Err(errno(libc::ESTALE));
    }
    stamp(out, meta)
}
enum MtpResult {
    Done(Option<PathBuf>),
    UseStaging,
}
fn mtp(fd: &File) -> bool {
    let mut stat = std::mem::MaybeUninit::<libc::statfs>::uninit();
    if unsafe { libc::fstatfs(fd.as_raw_fd(), stat.as_mut_ptr()) } != 0
        || unsafe { stat.assume_init() }.f_type != libc::FUSE_SUPER_MAGIC
    {
        return false;
    }
    let mut st = std::mem::MaybeUninit::<libc::statx>::uninit();
    if unsafe {
        libc::statx(
            fd.as_raw_fd(),
            c"".as_ptr(),
            libc::AT_EMPTY_PATH,
            libc::STATX_MNT_ID,
            st.as_mut_ptr(),
        )
    } != 0
    {
        return false;
    }
    let st = unsafe { st.assume_init() };
    let id = format!("{} ", st.stx_mnt_id);
    st.stx_mask & libc::STATX_MNT_ID != 0
        && fs::read_to_string("/proc/self/mountinfo").is_ok_and(|t| {
            t.lines()
                .any(|l| l.starts_with(&id) && l.contains(" - fuse.cutefish-mountd mtp://"))
        })
}
fn mtp_copy(
    s: &Path,
    d: &Path,
    mut policy: ConflictPolicy,
    c: &mut OperationContext<'_>,
) -> io::Result<MtpResult> {
    let (src, srcname) = parent(s)?;
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(fdpath(&src).join(srcname))?;
    let meta = f.metadata()?;
    if !meta.is_file() {
        return Err(errno(libc::EINVAL));
    }
    let (dest, base) = parent(d)?;
    let outbase = fs::canonicalize(fdpath(&dest))?;
    let mut name = base.to_owned();
    let mut i = 1;
    loop {
        c.checkpoint(Some(s))?;
        let p = fdpath(&dest).join(&name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&p)
        {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                policy = c.resolve(policy, s, d)?;
                match policy {
                    ConflictPolicy::KeepBoth => {
                        name = kept(base, false, i);
                        i += 1;
                        continue;
                    }
                    ConflictPolicy::Skip => return Ok(MtpResult::Done(None)),
                    ConflictPolicy::Replace => return Ok(MtpResult::UseStaging),
                    _ => return Err(e),
                }
            }
            Err(e) => return Err(e),
            Ok(out) => {
                let created = out.metadata()?;
                let res = write_regular(&f, &out, &meta, s, c)
                    .and_then(|_| out.sync_all())
                    .and_then(|_| c.checkpoint(Some(s)));
                if let Err(e) = res {
                    if fs::symlink_metadata(&p).is_ok_and(|m| same(&m, &created)) {
                        fs::remove_file(p)?
                    }
                    return Err(e);
                }
                c.files += 1;
                return Ok(MtpResult::Done(Some(outbase.join(name))));
            }
        }
    }
}
fn erase(p: &Path, display: &Path, c: &mut OperationContext<'_>) -> io::Result<()> {
    erase_inner(p, display, c, false)
}
fn erase_inner(
    p: &Path,
    display: &Path,
    c: &mut OperationContext<'_>,
    cleanup: bool,
) -> io::Result<()> {
    c.checkpoint(Some(display))?;
    let m = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if m.is_dir() {
        let f = dir(p, true)?;
        if !same(&m, &f.metadata()?) {
            return Err(errno(libc::ESTALE));
        }
        if mount_root(&f)? {
            return Err(errno(libc::EBUSY));
        }
        if cleanup {
            f.set_permissions(fs::Permissions::from_mode(0o700))?
        }
        for n in names(&f)? {
            erase_inner(&fdpath(&f).join(&n), &display.join(n), c, cleanup)?
        }
        c.checkpoint(Some(display))?;
        if !same(&fs::symlink_metadata(p)?, &m) {
            return Err(errno(libc::ESTALE));
        }
        fs::remove_dir(p)?
    } else {
        c.checkpoint(Some(display))?;
        unchanged(p, &m)?;
        fs::remove_file(p)?
    }
    c.files += 1;
    c.advance(0);
    Ok(())
}
fn merge(a: &File, b: &File, p: &Path, c: &mut OperationContext<'_>) -> io::Result<()> {
    for n in names(a)? {
        let s = fdpath(a).join(&n);
        let d = fdpath(b).join(&n);
        c.checkpoint(Some(&p.join(&n)))?;
        if fs::symlink_metadata(&s)?.is_dir() && fs::symlink_metadata(&d).is_ok_and(|x| x.is_dir())
        {
            let f = dir(&s, true)?;
            f.set_permissions(fs::Permissions::from_mode(0o700))?;
            let t = dir(&d, true)?;
            if mount_root(&t)? {
                return Err(errno(libc::EBUSY));
            }
            merge(&f, &t, &p.join(n), c)?;
            fs::remove_dir(s)?;
        } else {
            fs::rename(s, d)?
        }
    }
    Ok(())
}
fn kept(n: &OsStr, d: bool, i: u64) -> OsString {
    let b = n.as_bytes();
    let cut = b
        .iter()
        .rposition(|&b| b == b'.')
        .filter(|p| !d && *p + 1 < b.len())
        .unwrap_or(b.len());
    let mut out = b[..cut].to_vec();
    out.extend(format!(" ({i})").bytes());
    out.extend(&b[cut..]);
    OsString::from_vec(out)
}
// Apply the group policy only on the object actually opened. In particular never
// chmod the target of a symlink and never change permissions in a nested mount.
fn group_share(p: &Path, gid: u32) -> io::Result<()> {
    let st = fs::symlink_metadata(p)?;
    if st.is_symlink() {
        if st.gid() != gid
            && unsafe { libc::lchown(cstr(p.as_os_str())?.as_ptr(), u32::MAX, gid) } != 0
        {
            return Err(io::Error::last_os_error());
        }
        return Ok(());
    }
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(p)?;
    let actual = f.metadata()?;
    if !same(&st, &actual) {
        return Err(errno(libc::ESTALE));
    }
    if actual.is_dir() && mount_root(&f)? {
        return Err(errno(libc::EBUSY));
    }
    if actual.gid() != gid && unsafe { libc::fchown(f.as_raw_fd(), u32::MAX, gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if actual.mode() & 0o020 == 0 {
        f.set_permissions(fs::Permissions::from_mode((actual.mode() & 0o1777) | 0o020))?
    }
    if actual.is_dir() {
        for n in names(&f)? {
            group_share(&fdpath(&f).join(n), gid)?
        }
    }
    Ok(())
}
type Stamp = (u64, u64, u32, u64, i64, i64, i64, i64, u64);
type Tree = BTreeMap<PathBuf, Stamp>;
fn fingerprint(m: &Metadata) -> Stamp {
    (
        m.dev(),
        m.ino(),
        m.mode(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
        m.nlink(),
    )
}
fn snapshot(p: &Path, rel: &Path, out: &mut Tree, c: &OperationContext<'_>) -> io::Result<()> {
    c.checkpoint(None)?;
    let m = fs::symlink_metadata(p)?;
    out.insert(rel.into(), fingerprint(&m));
    if m.is_dir() {
        let f = dir(p, true)?;
        if !same(&m, &f.metadata()?) {
            return Err(errno(libc::ESTALE));
        }
        if mount_root(&f)? {
            return Err(errno(libc::EBUSY));
        }
        for n in names(&f)? {
            snapshot(&fdpath(&f).join(&n), &rel.join(n), out, c)?
        }
    }
    Ok(())
}
fn erase_verified(p: &Path, rel: &Path, tree: &Tree) -> io::Result<()> {
    erase_verified_links(p, rel, tree, &mut BTreeMap::new())
}
fn erase_verified_links(
    p: &Path,
    rel: &Path,
    tree: &Tree,
    links: &mut BTreeMap<(u64, u64), Stamp>,
) -> io::Result<()> {
    let m = fs::symlink_metadata(p)?;
    let initial = tree.get(rel).ok_or_else(|| errno(libc::ESTALE))?;
    let expected = links.get(&(initial.0, initial.1)).unwrap_or(initial);
    if *expected != fingerprint(&m) {
        return Err(errno(libc::ESTALE));
    }
    if m.is_dir() {
        let f = dir(p, true)?;
        if !same(&m, &f.metadata()?) || mount_root(&f)? {
            return Err(errno(libc::ESTALE));
        }
        for n in names(&f)? {
            erase_verified_links(&fdpath(&f).join(&n), &rel.join(n), tree, links)?
        }
        if !same(&fs::symlink_metadata(p)?, &m) {
            return Err(errno(libc::ESTALE));
        }
        fs::remove_dir(p)
    } else if m.nlink() > 1 {
        let guard = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
            .open(p)?;
        if fingerprint(&guard.metadata()?) != *expected {
            return Err(errno(libc::ESTALE));
        }
        fs::remove_file(p)?;
        let next = fingerprint(&guard.metadata()?);
        let mut adjusted = *expected;
        adjusted.6 = next.6;
        adjusted.7 = next.7;
        adjusted.8 -= 1;
        if adjusted != next {
            return Err(errno(libc::ESTALE));
        }
        links.insert((next.0, next.1), next);
        Ok(())
    } else {
        fs::remove_file(p)
    }
}
fn flush_at(parent: &File) -> io::Result<()> {
    if unsafe { libc::syncfs(parent.as_raw_fd()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
fn helper_stage(h: &ApplicationsFolder, p: &Path) -> io::Result<File> {
    let f = dir(p, true)?;
    let dest = fs::canonicalize(fdpath(&f))?;
    if dest.parent() != Some(h.folder()) || f.metadata()?.uid() != unsafe { libc::getuid() } {
        return Err(errno(libc::EACCES));
    }
    Ok(f)
}
fn copy_through_helper(
    h: &ApplicationsFolder,
    s: &Path,
    d: &Path,
    mut policy: ConflictPolicy,
    c: &mut OperationContext<'_>,
) -> io::Result<Option<PathBuf>> {
    h.authorize(&mut c.authorized, c.authorize)?;
    let staging = h.prepare().map_err(HelperError::into_io)?;
    let res = (|| {
        let hold = helper_stage(h, &staging)?;
        let (_, base) = parent(d)?;
        let dest = dir(h.folder(), true)?;
        let mut n = base.to_owned();
        let mut replace = false;
        let mut approved = None;
        let mut i = 1;
        loop {
            let path = fdpath(&dest).join(&n);
            match fs::symlink_metadata(&path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => break,
                Err(e) => return Err(e),
                Ok(m) => {
                    policy = c.resolve(policy, s, d)?;
                    match policy {
                        ConflictPolicy::Skip => return Ok(None),
                        ConflictPolicy::Fail | ConflictPolicy::Ask => {
                            return Err(errno(libc::EEXIST));
                        }
                        ConflictPolicy::Replace => {
                            if fs::symlink_metadata(s).is_ok_and(|s| same(&s, &m))
                                || m.is_dir() && mount_root(&dir(&path, true)?)?
                            {
                                return Err(errno(libc::EINVAL));
                            }
                            unchanged(&path, &m)?;
                            approved = Some(m);
                            replace = true;
                            break;
                        }
                        ConflictPolicy::KeepBoth => {
                            n = kept(base, m.is_dir(), i);
                            i += 1
                        }
                    }
                }
            }
        }
        LocalFileSystem::transfer(
            Kind::Copy,
            s,
            &fdpath(&hold).join(&n),
            ConflictPolicy::Fail,
            c,
        )?;
        c.checkpoint(Some(d))?;
        if let Some(m) = &approved {
            unchanged(&fdpath(&dest).join(&n), m)?
        }
        let result = h
            .publish(&staging, &n, replace)
            .map_err(HelperError::into_io)?;
        if result != h.folder().join(n) {
            return Err(errno(libc::EIO));
        }
        Ok(Some(result))
    })();
    if !matches!(res, Ok(Some(_))) {
        let _ = h.discard(&staging);
    }
    res
}
// Never let recursive tempdir cleanup cross a nested mount, even after a
// bundle exchange left the previous destination in the transaction directory.
struct Staging {
    path: PathBuf,
    _handle: File,
    anchored: PathBuf,
    identity: Metadata,
}
impl Staging {
    fn new(parent: &Path) -> io::Result<Self> {
        // The scratch space is created exclusively on the destination filesystem.
        // Raw errno is preserved for callers (not wrapped in a tempfile PathError).
        for _ in 0..16 {
            let p = parent.join(format!(
                ".lawn-file-{}",
                lawn_toolkit::base::uuid::Uuid::generate()
            ));
            match DirBuilder::new().mode(0o700).create(&p) {
                Ok(()) => {
                    let handle = dir(&p, true)?;
                    let identity = handle.metadata()?;
                    if identity.uid() != unsafe { libc::getuid() } || identity.mode() & 0o077 != 0 {
                        return Err(errno(libc::EACCES));
                    }
                    let anchored = fdpath(&handle);
                    return Ok(Self {
                        path: p,
                        identity,
                        _handle: handle,
                        anchored,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(errno(libc::EEXIST))
    }
    fn anchored_path(&self) -> &Path {
        &self.anchored
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path).is_ok_and(|m| same(&self.identity, &m)) {
            let _ = erase_inner(
                &self.path,
                &self.path,
                &mut OperationContext::default(),
                true,
            );
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Copy,
    Move,
    Link,
}
pub struct LocalFileSystem;
impl LocalFileSystem {
    pub fn can_change(folder: &Path) -> bool {
        cstr(folder.as_os_str())
            .is_ok_and(|p| unsafe { libc::access(p.as_ptr(), libc::W_OK | libc::X_OK) == 0 })
            || ApplicationsFolder::default().needs_helper(folder)
    }
    pub fn mkdir(p: &Path) -> io::Result<()> {
        let (f, n) = parent(p)?;
        fs::create_dir(fdpath(&f).join(n))
    }
    pub fn remove(p: &Path, c: &mut OperationContext<'_>) -> io::Result<()> {
        c.checkpoint(Some(p))?;
        let (f, n) = parent(p)?;
        let h = c.applications_folder.cloned().unwrap_or_default();
        if h.needs_helper(&fdpath(&f)) {
            let original = fs::symlink_metadata(fdpath(&f).join(n))?;
            h.authorize(&mut c.authorized, c.authorize)?;
            unchanged(&fdpath(&f).join(n), &original)?;
            let staging = h.release(n).map_err(HelperError::into_io)?;
            helper_stage(&h, &staging)?;
            return h.discard(&staging).map_err(HelperError::into_io);
        }
        erase(&fdpath(&f).join(n), p, c)
    }
    pub fn copy(
        s: &Path,
        d: &Path,
        p: ConflictPolicy,
        c: &mut OperationContext<'_>,
    ) -> io::Result<Option<PathBuf>> {
        Self::transfer(Kind::Copy, s, d, p, c)
    }
    pub fn move_file(
        s: &Path,
        d: &Path,
        p: ConflictPolicy,
        c: &mut OperationContext<'_>,
    ) -> io::Result<Option<PathBuf>> {
        Self::transfer(Kind::Move, s, d, p, c)
    }
    pub fn link(
        s: &Path,
        d: &Path,
        p: ConflictPolicy,
        c: &mut OperationContext<'_>,
    ) -> io::Result<Option<PathBuf>> {
        Self::transfer(Kind::Link, s, d, p, c)
    }
    fn transfer(
        k: Kind,
        s: &Path,
        d: &Path,
        mut policy: ConflictPolicy,
        c: &mut OperationContext<'_>,
    ) -> io::Result<Option<PathBuf>> {
        c.checkpoint(Some(s))?;
        let (srcdir, srcname) = parent(s)?;
        let (out, destname) = parent(d)?;
        let a = fs::canonicalize(fdpath(&srcdir))?.join(srcname);
        let outbase = fs::canonicalize(fdpath(&out))?;
        let b = outbase.join(destname);
        let src = fdpath(&srcdir).join(srcname);
        let old = fdpath(&out).join(destname);
        let srcmeta = if k == Kind::Link {
            fs::symlink_metadata(&src).ok()
        } else {
            Some(fs::symlink_metadata(&src)?)
        };
        let duplicate = k == Kind::Copy
            && a == b
            && matches!(policy, ConflictPolicy::Ask | ConflictPolicy::KeepBoth);
        if duplicate {
            policy = ConflictPolicy::KeepBoth
        }
        if !duplicate
            && (a == b
                || srcmeta
                    .as_ref()
                    .is_some_and(|m| m.is_dir() && b.starts_with(&a)))
        {
            return Err(errno(libc::EINVAL));
        }
        let h = c.applications_folder.cloned().unwrap_or_default();
        if k == Kind::Move && h.needs_helper(&fdpath(&srcdir)) {
            h.authorize(&mut c.authorized, c.authorize)?;
            if let Some(m) = &srcmeta {
                unchanged(&src, m)?;
            }
            let staging = h.release(srcname).map_err(HelperError::into_io)?;
            let hold = helper_stage(&h, &staging)?;
            let res = Self::transfer(Kind::Move, &fdpath(&hold).join(srcname), d, policy, c);
            if matches!(res, Ok(Some(_))) {
                h.discard(&staging).map_err(HelperError::into_io)?;
            } else {
                h.publish(&staging, srcname, false)
                    .map_err(HelperError::into_io)?;
            }
            return res;
        }
        if k != Kind::Link && h.needs_helper(&outbase) {
            let mut original = Tree::new();
            if k == Kind::Move {
                snapshot(&src, Path::new(""), &mut original, c)?;
            }
            if a.starts_with(&b)
                && !matches!(policy, ConflictPolicy::KeepBoth | ConflictPolicy::Skip)
            {
                return Err(errno(libc::EINVAL));
            }
            let res = copy_through_helper(&h, &src, d, policy, c)?;
            if k == Kind::Move && res.is_some() {
                flush_at(&out)?;
                let mut current = Tree::new();
                snapshot(
                    &src,
                    Path::new(""),
                    &mut current,
                    &OperationContext::default(),
                )?;
                if original != current {
                    return Err(errno(libc::ESTALE));
                }
                erase_verified(&src, Path::new(""), &original)?;
            }
            return Ok(res);
        }
        let mut approved_destination: Option<Metadata> = None;
        if let Ok(existing) = fs::symlink_metadata(&old) {
            if !duplicate && srcmeta.as_ref().is_some_and(|s| same(s, &existing)) {
                if k == Kind::Move
                    && a.parent() == b.parent()
                    && srcname != destname
                    && (existing.is_dir() || existing.nlink() == 1)
                {
                    let t = Staging::new(&fdpath(&out))?;
                    let temp = t.anchored_path().join("item");
                    rename(&src, &temp, libc::RENAME_NOREPLACE)?;
                    if let Err(e) = rename(&temp, &old, libc::RENAME_NOREPLACE) {
                        if rename(&temp, &src, libc::RENAME_NOREPLACE).is_err() {
                            std::mem::forget(t);
                        }
                        return Err(e);
                    }
                    return Ok(Some(b));
                }
                return Err(errno(libc::EINVAL));
            }
            policy = c.resolve(policy, s, d)?;
            if policy == ConflictPolicy::Replace {
                if a.starts_with(&b) {
                    return Err(errno(libc::EINVAL));
                }
                unchanged(&old, &existing)?;
                approved_destination = Some(existing);
            }
            if policy == ConflictPolicy::Skip {
                return Ok(None);
            }
            if matches!(policy, ConflictPolicy::Fail | ConflictPolicy::Ask) {
                return Err(errno(libc::EEXIST));
            }
        }
        if k == Kind::Copy
            && srcmeta.as_ref().is_some_and(|m| m.is_file())
            && mtp(&out)
            && let MtpResult::Done(result) = mtp_copy(s, d, policy, c)?
        {
            return Ok(result);
        }
        let dest_meta = out.metadata()?;
        let shared_gid = (dest_meta.mode() & 0o2020 == 0o2020).then_some(dest_meta.gid());
        let mut staged = k != Kind::Move;
        let mut tmp = None;
        let mut source_tree = Tree::new();
        let mut name = destname.to_owned();
        let mut i = 1;
        loop {
            if staged && tmp.is_none() {
                if k == Kind::Move {
                    snapshot(&src, Path::new(""), &mut source_tree, c)?;
                }
                let t = Staging::new(&fdpath(&out))?;
                let item = t.anchored_path().join("item");
                if k == Kind::Link {
                    symlink(s, &item)?
                } else {
                    copy_node(&src, &item, s, c)?;
                    if let Some(gid) = shared_gid {
                        group_share(&item, gid)?;
                    }
                }
                tmp = Some(t)
            }
            c.checkpoint(Some(d))?;
            if k == Kind::Move
                && let Some(m) = &srcmeta
            {
                unchanged(&src, m)?;
            }
            let payload = tmp
                .as_ref()
                .map(|t| t.anchored_path().join("item"))
                .unwrap_or_else(|| src.clone());
            let target = fdpath(&out).join(&name);
            match rename(&payload, &target, libc::RENAME_NOREPLACE) {
                Ok(()) => {}
                Err(e) if e.raw_os_error() == Some(libc::EXDEV) && !staged => {
                    staged = true;
                    continue;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    let encountered = fs::symlink_metadata(&target)?;
                    policy = c.resolve(policy, s, d)?;
                    if k == Kind::Move
                        && let Some(m) = &srcmeta
                    {
                        unchanged(&src, m)?
                    }
                    if policy == ConflictPolicy::Replace {
                        unchanged(
                            &target,
                            approved_destination.as_ref().unwrap_or(&encountered),
                        )?;
                        approved_destination = Some(encountered);
                    }
                    match policy {
                        ConflictPolicy::Fail | ConflictPolicy::Ask => return Err(e),
                        ConflictPolicy::Skip => return Ok(None),
                        ConflictPolicy::KeepBoth => {
                            name = kept(destname, fs::metadata(&old).is_ok_and(|m| m.is_dir()), i);
                            i += 1;
                            continue;
                        }
                        ConflictPolicy::Replace => {
                            if a.starts_with(outbase.join(&name)) {
                                return Err(errno(libc::EINVAL));
                            }
                            let to = fs::symlink_metadata(&target)?;
                            if staged {
                                flush_at(&out)?;
                            }
                            if srcmeta.as_ref().is_some_and(|v| same(v, &to)) {
                                return Err(errno(libc::EINVAL));
                            }
                            if fs::symlink_metadata(&payload)?.is_dir() && to.is_dir() {
                                if !staged {
                                    staged = true;
                                    continue;
                                }
                                let srcdir = dir(&payload, true)?;
                                let dstdir = dir(&target, true)?;
                                if mount_root(&dstdir)? {
                                    return Err(errno(libc::EBUSY));
                                }
                                if lawn_toolkit::base::application_bundle::bundle_path(d).as_deref()
                                    == Some(d)
                                {
                                    rename(&payload, &target, libc::RENAME_EXCHANGE)?
                                } else {
                                    srcdir.set_permissions(fs::Permissions::from_mode(0o700))?;
                                    merge(&srcdir, &dstdir, d, c)?;
                                    c.merged = true
                                }
                            } else if let Err(e) = fs::rename(&payload, &target) {
                                if e.raw_os_error() == Some(libc::EXDEV) && !staged {
                                    staged = true;
                                    continue;
                                }
                                return Err(e);
                            }
                        }
                    }
                }
                Err(e) => return Err(e),
            }
            if !staged
                && k == Kind::Move
                && let Some(gid) = shared_gid
            {
                group_share(&target, gid)?
            }
            if k == Kind::Move && staged {
                flush_at(&out)?;
                if !srcmeta
                    .as_ref()
                    .is_some_and(|st| fs::symlink_metadata(&src).is_ok_and(|m| same(st, &m)))
                {
                    return Err(errno(libc::ESTALE));
                }
                let mut current = Tree::new();
                snapshot(
                    &src,
                    Path::new(""),
                    &mut current,
                    &OperationContext::default(),
                )?;
                if current != source_tree {
                    return Err(errno(libc::ESTALE));
                }
                erase_verified(&src, Path::new(""), &source_tree)?
            } else if k != Kind::Copy {
                c.files += 1
            }
            return Ok(Some(outbase.join(name)));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mtp_final_name_and_cancel_only_owned_file() {
        let t = tempfile::tempdir().unwrap();
        let s = t.path().join("source");
        let d = t.path().join("file");
        let kept = t.path().join("file (1)");
        fs::write(&s, b"payload").unwrap();
        fs::write(&d, b"keep").unwrap();
        let cc = |_, _| {
            assert!(kept.exists());
            assert_eq!(fs::read_dir(t.path()).unwrap().count(), 3)
        };
        let mut c = OperationContext {
            progress: Some(&cc),
            ..Default::default()
        };
        assert!(
            matches!(mtp_copy(&s,&d,ConflictPolicy::KeepBoth,&mut c).unwrap(),MtpResult::Done(Some(p)) if p==kept)
        );
        assert_eq!(fs::read(&kept).unwrap(), b"payload");
        let n = t.path().join("new");
        let flag = Arc::new(AtomicBool::new(false));
        let cb = |_, _| flag.store(true, Ordering::Release);
        let mut c = OperationContext {
            canceled: flag.clone(),
            progress: Some(&cb),
            ..Default::default()
        };
        assert!(
            matches!(mtp_copy(&s,&n,ConflictPolicy::Fail,&mut c),Err(e)if e.raw_os_error()==Some(libc::ECANCELED))
        );
        assert!(!n.exists());
        assert_eq!(fs::read(&s).unwrap(), b"payload");
        assert_eq!(fs::read(&d).unwrap(), b"keep");
    }
}

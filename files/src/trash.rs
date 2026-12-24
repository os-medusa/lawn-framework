// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Freedesktop trash with a configurable mount table and home trash. Metadata and
//! file payload are reserved independently; a failed move never removes a prior item.
use crate::{
    FileSystemUrl, Url,
    linux::*,
    listing::FileItem,
    operations::{ConflictPolicy, LocalFileSystem, OperationContext},
    url::{errno, valid_name},
};
use lawn_toolkit::base::url::{percent_decoded, percent_encoded};
use std::{
    collections::{BTreeMap, HashSet},
    ffi::{CStr, OsStr, OsString},
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        },
    },
    path::{Component, Path, PathBuf},
    time::Duration,
};
/// A validated operation operand. A trash entry's parent is kept open, so an
/// ancestor cannot be exchanged for a symlink between validation and use.
pub struct PinnedPath {
    _parent: Option<File>,
    path: PathBuf,
    display: PathBuf,
}
impl PinnedPath {
    pub fn as_path(&self) -> &Path {
        &self.path
    }
    pub fn display_path(&self) -> &Path {
        &self.display
    }
}
#[derive(Clone, Debug)]
pub struct TrashStore {
    home: PathBuf,
    mounts: PathBuf,
}
#[derive(Clone, Debug)]
struct Bin {
    id: String,
    path: PathBuf,
    top: Option<PathBuf>,
}
struct OpenBin {
    root: File,
    files: File,
    info: File,
}
fn optdir(p: &Path, new: bool) -> io::Result<File> {
    if new {
        match DirBuilder::new().mode(0o700).create(p) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    let f = dir(p, true)?;
    let st = f.metadata()?;
    if st.uid() != unsafe { libc::getuid() } || st.mode() & 0o022 != 0 {
        return Err(errno(libc::EACCES));
    }
    Ok(f)
}
fn date_now() -> io::Result<String> {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut t = std::mem::MaybeUninit::uninit();
        if libc::localtime_r(&now, t.as_mut_ptr()).is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut out = [0i8; 32];
        if libc::strftime(
            out.as_mut_ptr(),
            32,
            c"%Y-%m-%dT%H:%M:%S".as_ptr(),
            t.as_ptr(),
        ) == 0
        {
            return Err(errno(libc::EINVAL));
        }
        Ok(CStr::from_ptr(out.as_ptr()).to_string_lossy().into_owned())
    }
}
fn parse_date(s: &str) -> Option<i64> {
    let mut b = s.as_bytes();
    fn digits(b: &mut &[u8], n: usize) -> Option<i32> {
        let (a, r) = b.split_at_checked(n)?;
        if !a.iter().all(u8::is_ascii_digit) {
            return None;
        }
        *b = r;
        Some(a.iter().fold(0, |v, x| v * 10 + i32::from(x - b'0')))
    }
    fn take(b: &mut &[u8], v: u8) -> Option<()> {
        *b = b.strip_prefix(&[v])?;
        Some(())
    }
    let y = digits(&mut b, 4)?;
    take(&mut b, b'-')?;
    let m = digits(&mut b, 2)?;
    take(&mut b, b'-')?;
    let d = digits(&mut b, 2)?;
    if !matches!(b.first(), Some(b'T' | b' ')) {
        return None;
    }
    b = &b[1..];
    let h = digits(&mut b, 2)?;
    take(&mut b, b':')?;
    let min = digits(&mut b, 2)?;
    let (mut sec, mut ms) = (0, 0);
    if b.starts_with(b":") {
        b = &b[1..];
        sec = digits(&mut b, 2)?;
        if matches!(b.first(), Some(b'.' | b',')) {
            b = &b[1..];
            if !b.first()?.is_ascii_digit() {
                return None;
            }
            let mut scale = 100;
            while b.first().is_some_and(u8::is_ascii_digit) {
                ms += digits(&mut b, 1)? * scale;
                scale /= 10
            }
        }
    }
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || min > 59 || sec > 59 {
        return None;
    }
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    t.tm_year = y - 1900;
    t.tm_mon = m - 1;
    t.tm_mday = d;
    t.tm_hour = h;
    t.tm_min = min;
    t.tm_sec = sec;
    t.tm_isdst = -1;
    let instant = match b {
        [] => unsafe { libc::mktime(&mut t) },
        b"Z" => unsafe { libc::timegm(&mut t) },
        [sign @ (b'+' | b'-'), rest @ ..] => {
            let sign = if *sign == b'+' { 1 } else { -1 };
            let mut r = rest;
            let h = digits(&mut r, 2)?;
            r = r.strip_prefix(b":").unwrap_or(r);
            let m = if r.is_empty() { 0 } else { digits(&mut r, 2)? };
            if !r.is_empty() || m > 59 || h > 23 {
                return None;
            }
            (unsafe { libc::timegm(&mut t) }) - i64::from(sign * (h * 3600 + m * 60))
        }
        _ => return None,
    };
    Some(instant * 1000 + i64::from(ms))
}
fn info_name(n: &OsStr) -> OsString {
    let mut n = n.to_owned();
    n.push(".trashinfo");
    n
}
fn existing(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
fn allowed(top: &Path, t: &[u8]) -> bool {
    if ["/proc", "/sys", "/dev", "/run"]
        .iter()
        .any(|p| top.starts_with(p))
        && !top.starts_with("/run/media")
    {
        return false;
    }
    !b"proc sysfs devtmpfs devpts cgroup cgroup2 debugfs tracefs securityfs bpf pstore autofs mqueue hugetlbfs configfs fusectl efivarfs nsfs binfmt_misc rpc_pipefs tmpfs ramfs fuse.portal fuse.gvfsd-fuse fuse.cutefish-mountd nfs nfs4 cifs smb3 smbfs ncpfs afs ceph 9p glusterfs coda davfs fuse.sshfs fuse.rclone fuse.davfs2".split(|&c|c==b' ').any(|k|k==t)
}
fn unescape(s: &[u8]) -> OsString {
    let mut b = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if s[i] == 92
            && i + 3 < s.len()
            && s[i + 1..i + 4].iter().all(|x| (b'0'..=b'7').contains(x))
        {
            b.push(
                ((s[i + 1] - 48) as u16 * 64 + (s[i + 2] - 48) as u16 * 8 + (s[i + 3] - 48) as u16)
                    as u8,
            );
            i += 4
        } else {
            b.push(s[i]);
            i += 1
        }
    }
    OsString::from_vec(b)
}
fn mounted(p: &Path) -> io::Result<BTreeMap<PathBuf, (bool, bool)>> {
    let mut out = BTreeMap::new();
    for line in fs::read(p)?.split(|&x| x == 10) {
        let f: Vec<_> = line.split(|&x| x == 32).collect();
        let Some(sep) = f.iter().skip(6).position(|x| *x == b"-").map(|i| i + 6) else {
            continue;
        };
        if sep + 1 >= f.len() {
            continue;
        }
        let p = PathBuf::from(unescape(f[4]));
        if p.is_absolute() {
            let a = allowed(&p, f[sep + 1]);
            let phone = f[sep + 1] == b"fuse.cutefish-mountd"
                && f.get(sep + 2).is_some_and(|x| x.starts_with(b"mtp://"));
            let home = !p.starts_with("/run/media") && !p.starts_with("/media") && !phone;
            out.insert(p, (a, home));
        }
    }
    Ok(out)
}
fn bin(top: &Path, shared: bool) -> Bin {
    let prefix = if shared { 's' } else { 'u' };
    let id = format!(
        "{prefix}{}",
        top.as_os_str()
            .as_bytes()
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<String>()
    );
    let uid = unsafe { libc::getuid() };
    Bin {
        id,
        path: if shared {
            top.join(".Trash").join(uid.to_string())
        } else {
            top.join(format!(".Trash-{uid}"))
        },
        top: Some(top.into()),
    }
}
impl Bin {
    fn root(&self, create: bool) -> io::Result<File> {
        let held;
        if let Some(top) = &self.top {
            if self.id.starts_with('s') {
                let shared = dir(&top.join(".Trash"), true)?;
                if shared.metadata()?.mode() & 0o1000 == 0 {
                    return Err(errno(libc::EACCES));
                }
                held = shared;
            } else {
                held = dir(top, true)?
            }
        } else {
            let parent = self.path.parent().ok_or_else(|| errno(libc::EINVAL))?;
            if create {
                fs::create_dir_all(parent)?
            }
            held = dir(parent, false)?
        }
        let name = self.path.file_name().ok_or_else(|| errno(libc::EINVAL))?;
        optdir(&fdpath(&held).join(name), create)
    }
    fn open(&self, create: bool) -> io::Result<OpenBin> {
        let root = self.root(create)?;
        let files = optdir(&fdpath(&root).join("files"), create)?;
        let info = optdir(&fdpath(&root).join("info"), create)?;
        Ok(OpenBin { root, files, info })
    }
    fn url(&self) -> Url {
        let mut u = Url::parse("trash:/");
        u.set_path(format!("/{}", self.id));
        u
    }
}
fn unlink_optional(p: &Path) -> io::Result<()> {
    match fs::remove_file(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}
fn lock_root(root: &File, c: &OperationContext<'_>) -> io::Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(fdpath(root).join(".lock"))?;
    if !f.metadata()?.is_file() {
        return Err(errno(libc::EINVAL));
    }
    loop {
        c.checkpoint(None)?;
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(f);
        }
        let e = io::Error::last_os_error();
        if !matches!(
            e.raw_os_error(),
            Some(libc::EWOULDBLOCK) | Some(libc::EINTR)
        ) {
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(25))
    }
}
impl OpenBin {
    fn forget_size(&self, n: &OsStr) -> io::Result<()> {
        let p = fdpath(&self.root).join("directorysizes");
        let f = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&p)
        {
            Ok(f) => f,
            Err(e)
                if e.kind() == io::ErrorKind::NotFound || e.raw_os_error() == Some(libc::ELOOP) =>
            {
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        if !f.metadata()?.is_file() {
            return Ok(());
        }
        let mut bytes = vec![];
        f.take(8 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(errno(libc::EFBIG));
        }
        let mut keep = vec![];
        let mut changed = false;
        for l in bytes.split(|&b| b == 10).filter(|l| !l.is_empty()) {
            if l.splitn(3, |&b| b == b' ')
                .nth(2)
                .is_some_and(|s| percent_decoded(s) == n.as_bytes())
            {
                changed = true
            } else {
                keep.extend_from_slice(l);
                keep.push(10)
            }
        }
        if changed {
            lawn_toolkit::base::file::write_atomically(p, keep)?
        }
        Ok(())
    }

    fn lock(&self, c: &OperationContext<'_>) -> io::Result<File> {
        lock_root(&self.root, c)
    }
    fn details(&self, b: &Bin, n: &OsStr) -> io::Result<(Option<PathBuf>, Option<i64>)> {
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(fdpath(&self.info).join(info_name(n)))
            .map_err(|e| {
                if e.raw_os_error() == Some(libc::ELOOP) {
                    errno(libc::EACCES)
                } else {
                    e
                }
            })?;
        if !f.metadata()?.is_file() {
            return Err(errno(libc::EACCES));
        }
        let mut bytes = vec![];
        f.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > 1024 * 1024 {
            return Err(errno(libc::EFBIG));
        }
        let mut group = false;
        let mut path = None;
        let mut dt = None;
        for l in bytes.split(|&c| c == 10).map(<[u8]>::trim_ascii) {
            if l.starts_with(b"[") {
                group = l == b"[Trash Info]"
            } else if group && let Some(v) = l.strip_prefix(b"Path=") {
                let raw = percent_decoded(v);
                if raw.is_empty()
                    || raw.contains(&0)
                    || raw.split(|&c| c == b'/').any(|s| s == b"." || s == b"..")
                {
                    continue;
                }
                let p = PathBuf::from(OsString::from_vec(raw));
                path = match &b.top {
                    None if p.is_absolute() => Some(p),
                    Some(top) if !p.is_absolute() => Some(top.join(p)),
                    Some(top) if p.is_absolute() && p != *top && p.starts_with(top) => Some(p),
                    _ => None,
                }
            } else if group && let Some(v) = l.strip_prefix(b"DeletionDate=") {
                dt = std::str::from_utf8(v).ok().and_then(parse_date)
            }
        }
        Ok((path, dt))
    }
}
impl TrashStore {
    pub fn new(home: PathBuf, mount_table: PathBuf) -> Self {
        Self {
            home,
            mounts: mount_table,
        }
    }
    pub fn system() -> Self {
        Self::new(FileSystemUrl::trash_root(), "/proc/self/mountinfo".into())
    }
    pub(crate) fn is_system_mounts(&self) -> bool {
        self.mounts == Path::new("/proc/self/mountinfo")
    }
    fn home_bin(&self) -> Bin {
        Bin {
            id: "home".into(),
            path: self.home.clone(),
            top: None,
        }
    }
    fn bins(&self) -> io::Result<Vec<Bin>> {
        let home = self.home_bin();
        let mut seen = HashSet::new();
        if let Ok(m) = home.root(false).and_then(|f| f.metadata()) {
            seen.insert((m.dev(), m.ino()));
        }
        let mut bins = vec![home];
        for (top, (a, _)) in mounted(&self.mounts).unwrap_or_default() {
            if a {
                for shared in [true, false] {
                    let b = bin(&top, shared);
                    if let Ok(m) = b.root(false).and_then(|f| f.metadata())
                        && seen.insert((m.dev(), m.ino()))
                    {
                        bins.push(b)
                    }
                }
            }
        }
        Ok(bins)
    }
    fn resolve(&self, u: &Url) -> io::Result<(Bin, OsString)> {
        FileSystemUrl::new(u.clone())?;
        if u.scheme() != "trash" {
            return Err(errno(libc::EINVAL));
        }
        let p = u.path().as_bytes();
        let mut it = p[1..].split(|&x| x == b'/');
        let id = it.next().unwrap_or_default();
        let n = OsStr::from_bytes(it.next().ok_or_else(|| errno(libc::EINVAL))?);
        valid_name(n)?;
        if it.next().is_some() {
            return Err(errno(libc::EINVAL));
        }
        self.bins()?
            .into_iter()
            .find(|b| b.id.as_bytes() == id)
            .map(|b| (b, n.into()))
            .ok_or_else(|| errno(libc::ENOENT))
    }
    pub fn list(&self, hidden: bool, c: &OperationContext<'_>) -> io::Result<Vec<FileItem>> {
        self.list_url(&Url::parse("trash:/"), hidden, c)
    }
    pub fn list_url(
        &self,
        u: &Url,
        hidden: bool,
        c: &OperationContext<'_>,
    ) -> io::Result<Vec<FileItem>> {
        FileSystemUrl::new(u.clone())?;
        if u.scheme() != "trash" {
            return crate::listing::FileEnumerator::list_at(u, &self.local_path(u)?, hidden, c);
        }
        let raw = u.path().as_bytes().strip_prefix(b"/").unwrap_or_default();
        if raw.contains(&b'/') {
            let pin = self.pinned_path(u)?;
            let f = dir(pin.as_path(), true)?;
            let mut items = vec![];
            for n in names(&f)? {
                c.checkpoint(None)?;
                if hidden || !n.as_bytes().starts_with(b".") {
                    items.push(FileItem::at(u.child(&n)?, pin.display_path().join(n)))
                }
            }
            return Ok(items);
        }
        let mut out = vec![];
        for b in self.bins()? {
            if !raw.is_empty() && b.id.as_bytes() != raw {
                continue;
            }
            c.checkpoint(None)?;
            let root = match b.root(false) {
                Ok(x) => x,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            let files = match optdir(&fdpath(&root).join("files"), false) {
                Ok(x) => x,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            let details = b.open(false).ok();
            for n in names(&files)? {
                c.checkpoint(None)?;
                if !hidden && n.as_bytes().starts_with(b".") {
                    continue;
                }
                let mut x = FileItem::at(b.url().child(&n)?, b.path.join("files").join(&n));
                if let Some((p, t)) = details.as_ref().and_then(|o| o.details(&b, &n).ok()) {
                    x.original_path = p;
                    x.deletion_time = t;
                }
                out.push(x);
            }
        }
        Ok(out)
    }
    pub fn item(&self, u: Url) -> io::Result<FileItem> {
        let mut x = FileItem::at(u.clone(), self.local_path(&u)?);
        if let Ok((b, n)) = self.resolve(&u)
            && let Ok(bin) = b.open(false)
            && let Ok((p, t)) = bin.details(&b, &n)
        {
            x.original_path = p;
            x.deletion_time = t
        }
        Ok(x)
    }
    pub(crate) fn watch_plan(&self) -> io::Result<(Vec<PathBuf>, crate::model::Entries)> {
        let mut paths = vec![];
        let mut entries = crate::model::Entries::new();
        for b in self.bins()? {
            if let Some(parent) = b.path.parent()
                && let Some(n) = b.path.file_name()
            {
                entries.entry(parent.into()).or_default().push(n.into())
            }
            let files = b.path.join("files");
            if b.root(false).is_ok() {
                if fs::symlink_metadata(&files).is_ok_and(|st| {
                    st.is_dir() && st.uid() == unsafe { libc::getuid() } && st.mode() & 0o022 == 0
                }) {
                    paths.push(files)
                } else {
                    entries
                        .entry(b.path.clone())
                        .or_default()
                        .push("files".into());
                }
            }
        }
        let uid = unsafe { libc::getuid() }.to_string();
        for (p, (ok, _)) in mounted(&self.mounts).unwrap_or_default() {
            if !ok || p == Path::new("/") {
                continue;
            }
            if cstr(p.as_os_str())
                .is_ok_and(|s| unsafe { libc::access(s.as_ptr(), libc::W_OK | libc::X_OK) == 0 })
            {
                entries
                    .entry(p.clone())
                    .or_default()
                    .extend([".Trash".into(), format!(".Trash-{uid}").into()]);
                if dir(&p.join(".Trash"), true).is_ok() {
                    entries
                        .entry(p.join(".Trash"))
                        .or_default()
                        .push(uid.clone().into());
                }
            }
        }
        if self.mounts != Path::new("/proc/self/mountinfo")
            && let (Some(p), Some(n)) = (self.mounts.parent(), self.mounts.file_name())
        {
            entries.entry(p.into()).or_default().push(n.into())
        }
        Ok((paths, entries))
    }
    pub fn trash(&self, u: &Url, c: &mut OperationContext<'_>) -> io::Result<Url> {
        let path = FileSystemUrl::new(u.clone())?.local_path()?;
        if !u.is_local_file() {
            return Err(errno(libc::EINVAL));
        }
        let (par, n) = parent(&path)?;
        let original = fs::canonicalize(fdpath(&par))?.join(n);
        let mut b = self.home_bin();
        let h = b.open(true)?;
        let home_dev = h.root.metadata()?.dev();
        let m = mounted(&self.mounts)?;
        if let Some((top, (can, allow_home))) = m
            .iter()
            .filter(|(p, _)| original.starts_with(p))
            .max_by_key(|(p, _)| p.components().count())
            && *top != Path::new("/")
            && (par.metadata()?.dev() != home_dev || !*allow_home)
        {
            if *can {
                let shared = bin(top, true);
                let own = bin(top, false);
                if shared.open(true).is_ok() {
                    b = shared
                } else if own.open(true).is_ok() {
                    b = own
                } else if !allow_home {
                    return Err(errno(libc::EXDEV));
                }
            } else if !allow_home {
                return Err(errno(libc::EXDEV));
            }
        }
        for root in [self.home.clone(), b.path.clone()] {
            if original.starts_with(&root) || root.starts_with(&original) {
                return Err(errno(libc::EINVAL));
            }
        }
        if let Some(top) = &b.top {
            for k in [true, false] {
                if original.starts_with(bin(top, k).path) {
                    return Err(errno(libc::EINVAL));
                }
            }
        }
        let op = b.open(true)?;
        let _lock = op.lock(c)?;
        let base = &n.as_bytes()[..n.as_bytes().len().min(180)];
        let mut iter = 0u64;
        loop {
            c.checkpoint(Some(&path))?;
            let mut v = base.to_vec();
            if iter > 0 {
                v.extend(format!("-{iter}").bytes())
            }
            iter += 1;
            let name = OsString::from_vec(v);
            let info = fdpath(&op.info).join(info_name(&name));
            let file = fdpath(&op.files).join(&name);
            if existing(&file)? {
                continue;
            }
            let mut f = match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&info)
            {
                Ok(v) => v,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            };
            let stashed = b
                .top
                .as_ref()
                .and_then(|top| original.strip_prefix(top).ok())
                .unwrap_or(&original);
            let result = (|| {
                writeln!(
                    f,
                    "[Trash Info]\nPath={}\nDeletionDate={}",
                    percent_encoded(stashed.as_os_str().as_bytes(), "/"),
                    date_now()?
                )?;
                f.sync_all()?;
                LocalFileSystem::move_file(&fdpath(&par).join(n), &file, ConflictPolicy::Fail, c)?;
                Ok::<(), io::Error>(())
            })();
            if let Err(e) = result {
                if !existing(&file)? {
                    fs::remove_file(info)?
                }
                return Err(e);
            }
            return b.url().child(&name);
        }
    }
    pub fn restore(
        &self,
        u: &Url,
        policy: ConflictPolicy,
        c: &mut OperationContext<'_>,
    ) -> io::Result<Option<Url>> {
        let (b, n) = self.resolve(u)?;
        let op = b.open(false)?;
        let _lock = op.lock(c)?;
        let (path, _) = op.details(&b, &n)?;
        let p = path.ok_or_else(|| errno(libc::EINVAL))?;
        let mut parentfd = dir(b.top.as_deref().unwrap_or(Path::new("/")), true)?;
        let root = b.top.as_deref().unwrap_or(Path::new("/"));
        let rel = p.strip_prefix(root).map_err(|_| errno(libc::EXDEV))?;
        let name = p.file_name().ok_or_else(|| errno(libc::EINVAL))?;
        valid_name(name)?;
        for comp in rel
            .parent()
            .ok_or_else(|| errno(libc::EINVAL))?
            .components()
        {
            let Component::Normal(n) = comp else {
                return Err(errno(libc::EINVAL));
            };
            let x = fdpath(&parentfd).join(n);
            match fs::create_dir(&x) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            parentfd = dir(&x, true).map_err(|e| {
                if b.top.is_some() && fs::symlink_metadata(&x).is_ok_and(|m| m.is_symlink()) {
                    errno(libc::EXDEV)
                } else {
                    e
                }
            })?;
        }
        let actual = LocalFileSystem::move_file(
            &fdpath(&op.files).join(&n),
            &fdpath(&parentfd).join(name),
            policy,
            c,
        )?;
        if actual.is_some() {
            unlink_optional(&fdpath(&op.info).join(info_name(&n)))?;
            op.forget_size(&n)?
        }
        Ok(actual.map(Url::from_local_file))
    }
    pub fn local_path(&self, u: &Url) -> io::Result<PathBuf> {
        Ok(self.pinned_path(u)?.display)
    }
    pub fn pinned_path(&self, u: &Url) -> io::Result<PinnedPath> {
        let display =
            FileSystemUrl::new(u.clone())?.resolve(&self.home, unsafe { libc::getuid() })?;
        if u.is_local_file() {
            return Ok(PinnedPath {
                _parent: None,
                path: display.clone(),
                display,
            });
        }
        let mut parts = u.path().as_bytes()[1..]
            .split(|b| *b == b'/')
            .filter(|s| !s.is_empty());
        let id = parts.next().unwrap_or(b"home");
        let bin = if id == b"home" {
            self.home_bin()
        } else {
            self.bins()?
                .into_iter()
                .find(|b| b.id.as_bytes() == id)
                .ok_or_else(|| errno(libc::ENOENT))?
        };
        let root = bin.root(false)?;
        let parts: Vec<_> = parts.map(OsStr::from_bytes).collect();
        if parts.is_empty() {
            return Ok(PinnedPath {
                path: fdpath(&root).join("files"),
                display,
                _parent: Some(root),
            });
        }
        let mut fd = optdir(&fdpath(&root).join("files"), false)?;
        for n in &parts[..parts.len() - 1] {
            valid_name(n)?;
            fd = dir(&fdpath(&fd).join(n), true)?;
        }
        let n = parts[parts.len() - 1];
        valid_name(n)?;
        Ok(PinnedPath {
            path: fdpath(&fd).join(n),
            display,
            _parent: Some(fd),
        })
    }
    pub fn original_path(&self, u: &Url) -> io::Result<PathBuf> {
        let (b, n) = self.resolve(u)?;
        b.open(false)?
            .details(&b, &n)?
            .0
            .ok_or_else(|| errno(libc::EINVAL))
    }
    /// Remove one item or a descendant, never following a symlink out of its bin.
    pub fn remove(&self, u: &Url, c: &mut OperationContext<'_>) -> io::Result<()> {
        if u.is_local_file() {
            return LocalFileSystem::remove(&self.local_path(u)?, c);
        }
        FileSystemUrl::new(u.clone())?;
        let components: Vec<_> = u.path().as_bytes()[1..]
            .split(|&b| b == b'/')
            .map(OsStr::from_bytes)
            .collect();
        if components.len() < 2 {
            return Err(errno(libc::EINVAL));
        }
        for n in &components[1..] {
            valid_name(n)?
        }
        let b = self
            .bins()?
            .into_iter()
            .find(|b| b.id.as_bytes() == components[0].as_bytes())
            .ok_or_else(|| errno(libc::ENOENT))?;
        let op = b.open(false)?;
        let _lock = op.lock(c)?;
        let mut hold = op.files.try_clone()?;
        for n in &components[1..components.len() - 1] {
            hold = dir(&fdpath(&hold).join(n), true)?
        }
        let n = components[components.len() - 1];
        LocalFileSystem::remove(&fdpath(&hold).join(n), c)?;
        if components.len() == 2 {
            unlink_optional(&fdpath(&op.info).join(info_name(n)))?;
            op.forget_size(n)?
        }
        Ok(())
    }
    pub fn empty(&self, c: &mut OperationContext<'_>) -> io::Result<()> {
        let mut first = None;
        for b in self.bins()? {
            c.checkpoint(None)?;
            let r = (|| {
                let root = match b.root(false) {
                    Ok(f) => f,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
                    Err(e) => return Err(e),
                };
                let _lock = lock_root(&root, c)?;
                let optional = |n: &str| match optdir(&fdpath(&root).join(n), false) {
                    Ok(f) => Ok(Some(f)),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(e),
                };
                let info = optional("info")?;
                if let Some(files) = optional("files")? {
                    for n in names(&files)? {
                        LocalFileSystem::remove(&fdpath(&files).join(&n), c)?;
                        if let Some(info) = &info {
                            unlink_optional(&fdpath(info).join(info_name(&n)))?
                        }
                    }
                }
                if let Some(info) = info {
                    for n in names(&info)? {
                        if n.as_bytes().ends_with(b".trashinfo") {
                            LocalFileSystem::remove(&fdpath(&info).join(n), c)?
                        }
                    }
                }
                unlink_optional(&fdpath(&root).join("directorysizes"))
            })();
            if let Err(e) = r {
                if e.raw_os_error() == Some(libc::ECANCELED) {
                    return Err(e);
                }
                if first.is_none() {
                    first = Some(e)
                }
            }
        }
        first.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn only_eligible_volume_roots_get_watches() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        let table = p.join("mountinfo");
        let mut contents = String::new();
        for (n, typ) in [
            ("memory", "tmpfs"),
            ("private", "ext4"),
            ("stick", "vfat"),
            ("data", "ext4"),
            ("remote", "nfs"),
        ] {
            let path = p.join(n);
            fs::create_dir(&path).unwrap();
            contents.push_str(&format!(
                "32 1 0:5 / {} rw - {typ} fixture rw\n",
                path.display()
            ));
        }
        contents.push_str(
            "1 1 0:1 / / rw - ext4 fixture rw\n31 1 0:1 / /run/user/999 rw - fuse.app fixture rw\n",
        );
        fs::write(&table, contents).unwrap();
        fs::set_permissions(p.join("private"), fs::Permissions::from_mode(0o000)).unwrap();
        let store = TrashStore::new(p.join("Trash"), table);
        let (_, watched) = store.watch_plan().unwrap();
        fs::set_permissions(p.join("private"), fs::Permissions::from_mode(0o700)).unwrap();
        for n in ["/", "/proc", "/run/user/999"] {
            assert!(!watched.contains_key(Path::new(n)))
        }
        for n in ["memory", "remote"] {
            assert!(!watched.contains_key(&p.join(n)))
        }
        if unsafe { libc::getuid() } != 0 {
            assert!(!watched.contains_key(&p.join("private")))
        }
        for n in ["stick", "data"] {
            assert!(watched.contains_key(&p.join(n)))
        }
    }
}

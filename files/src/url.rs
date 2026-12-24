// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use lawn_toolkit::base::{
    paths,
    url::{percent_decoded, percent_encoded},
};
use std::{
    ffi::{OsStr, OsString},
    fmt, io,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};
pub(crate) fn errno(n: i32) -> io::Error {
    io::Error::from_raw_os_error(n)
}
pub(crate) fn valid_name(n: &OsStr) -> io::Result<()> {
    let b = n.as_bytes();
    if b.is_empty() || b == b"." || b == b".." || b.contains(&b'/') || b.contains(&0) {
        Err(errno(libc::EINVAL))
    } else {
        Ok(())
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct FilePath(OsString);
impl FilePath {
    pub fn new(path: impl AsRef<OsStr>) -> io::Result<Self> {
        let p = path.as_ref();
        if p.is_empty() || p.as_bytes().contains(&0) {
            return Err(errno(libc::EINVAL));
        }
        Ok(Self(p.into()))
    }
    pub fn bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
    pub fn as_path(&self) -> &Path {
        Path::new(&self.0)
    }
    pub fn parent(&self) -> Self {
        let b = strip(self.bytes());
        let p = match b.iter().rposition(|&c| c == b'/') {
            None => b".".as_slice(),
            Some(0) => b"/",
            Some(i) => &b[..i],
        };
        Self(OsStr::from_bytes(p).into())
    }
    pub fn child(&self, name: impl AsRef<OsStr>) -> io::Result<Self> {
        let n = name.as_ref();
        valid_name(n)?;
        let mut p = self.0.clone();
        if !self.bytes().ends_with(b"/") {
            p.push("/")
        }
        p.push(n);
        Ok(Self(p))
    }
}
fn strip(mut s: &[u8]) -> &[u8] {
    while s.len() > 1 && s.ends_with(b"/") {
        s = &s[..s.len() - 1]
    }
    s
}

/// Native path bytes are kept decoded and escaped only when serialized.
#[derive(Clone, Debug, Default)]
pub struct Url {
    valid: bool,
    authority: bool,
    scheme: String,
    user: Vec<u8>,
    host: Vec<u8>,
    port: Option<u16>,
    path: OsString,
    query: Option<Vec<u8>>,
    fragment: Option<Vec<u8>>,
}
impl Url {
    pub fn parse(s: &str) -> Self {
        if s.is_empty() {
            return Self::default();
        }
        let mut u = Self::default();
        let mut rest = s;
        if let Some((scheme, tail)) = rest.split_once(':')
            && scheme
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
        {
            u.scheme = scheme.to_ascii_lowercase();
            rest = tail;
        }
        if let Some((a, b)) = rest.split_once('#') {
            u.fragment = Some(percent_decoded(b));
            rest = a
        }
        if let Some((a, b)) = rest.split_once('?') {
            u.query = Some(percent_decoded(b));
            rest = a
        }
        if let Some(after) = rest.strip_prefix("//") {
            u.authority = true;
            let (mut auth, tail) = after.split_at(after.find('/').unwrap_or(after.len()));
            rest = tail;
            if let Some((userinfo, h)) = auth.rsplit_once('@') {
                u.user = percent_decoded(userinfo);
                auth = h;
            }
            if let Some((host, digits)) = auth.rsplit_once(':')
                && !digits.contains(']')
            {
                if !digits.is_empty() {
                    if !digits.bytes().all(|b| b.is_ascii_digit()) {
                        return u;
                    }
                    match digits.parse() {
                        Ok(p) => u.port = Some(p),
                        Err(_) => return u,
                    }
                }
                auth = host;
            }
            u.host = percent_decoded(auth);
            u.host.make_ascii_lowercase();
        }
        u.path = OsString::from_vec(percent_decoded(rest));
        u.valid = true;
        u
    }
    pub fn from_local_file(p: impl AsRef<Path>) -> Self {
        Self {
            valid: true,
            authority: true,
            scheme: "file".into(),
            path: p.as_ref().as_os_str().into(),
            ..Self::default()
        }
    }
    pub fn is_valid(&self) -> bool {
        self.valid
    }
    pub fn is_empty(&self) -> bool {
        self.scheme.is_empty()
            && !self.authority
            && self.path.is_empty()
            && self.query.is_none()
            && self.fragment.is_none()
    }
    pub fn scheme(&self) -> &str {
        &self.scheme
    }
    pub fn is_local_file(&self) -> bool {
        self.scheme == "file"
    }
    pub fn host(&self) -> &[u8] {
        &self.host
    }
    pub fn user_info(&self) -> &[u8] {
        &self.user
    }
    pub fn port(&self) -> Option<u16> {
        self.port
    }
    pub fn query(&self) -> Option<&[u8]> {
        self.query.as_deref()
    }
    pub fn fragment(&self) -> Option<&[u8]> {
        self.fragment.as_deref()
    }
    pub fn path(&self) -> &OsStr {
        &self.path
    }
    pub fn set_scheme(&mut self, s: &str) {
        self.scheme = s.to_ascii_lowercase();
        self.valid = true;
    }
    pub fn set_path(&mut self, p: impl AsRef<OsStr>) {
        self.path = p.as_ref().into();
        self.valid = true;
    }
    pub fn file_name(&self) -> &OsStr {
        OsStr::from_bytes(
            self.path
                .as_bytes()
                .rsplit(|&b| b == b'/')
                .next()
                .unwrap_or_default(),
        )
    }
    pub fn to_local_file(&self) -> Option<PathBuf> {
        if !self.is_local_file() {
            return None;
        }
        if self.host.is_empty() || self.host == b"localhost" {
            return Some((&self.path).into());
        }
        let mut p = b"//".to_vec();
        p.extend(&self.host);
        p.extend(self.path.as_bytes());
        Some(OsString::from_vec(p).into())
    }
    pub fn stripped_trailing_slash(&self) -> Self {
        let mut u = self.clone();
        u.set_path(OsStr::from_bytes(strip(self.path.as_bytes())));
        u
    }
    pub fn folder(&self) -> Self {
        let b = self.path.as_bytes();
        let i = b.iter().rposition(|&v| v == b'/').map_or(0, |i| i + 1);
        let mut u = self.clone();
        u.set_path(OsStr::from_bytes(strip(&b[..i])));
        u
    }
    pub fn up(&self) -> Self {
        let mut u = self.stripped_trailing_slash();
        if let Ok(p) = FilePath::new(&u.path) {
            u.set_path(p.parent().0)
        } else {
            u.set_path(".")
        }
        u
    }
    pub fn child(&self, n: &OsStr) -> io::Result<Self> {
        let mut u = self.clone();
        u.set_path(FilePath::new(&self.path)?.child(n)?.0);
        Ok(u)
    }
}
impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.valid {
            return Ok(());
        }
        if !self.scheme.is_empty() {
            write!(f, "{}:", self.scheme)?
        }
        if self.authority {
            write!(f, "//")?;
            if !self.user.is_empty() {
                write!(f, "{}@", percent_encoded(&self.user, "!$&'()*+,;=:"))?
            }
            write!(f, "{}", percent_encoded(&self.host, "!$&'()*+,;=:[]"))?;
            if let Some(p) = self.port {
                write!(f, ":{p}")?
            }
        }
        write!(
            f,
            "{}",
            percent_encoded(self.path.as_bytes(), "!$&'()*+,;=:@/[]")
        )?;
        for (tag, v) in [('?', &self.query), ('#', &self.fragment)] {
            if let Some(v) = v {
                write!(f, "{tag}{}", percent_encoded(v, "!$&'()*+,;=:@/?[]"))?
            }
        }
        Ok(())
    }
}
#[derive(PartialEq, Eq, Hash)]
struct UrlKey<'a> {
    valid: bool,
    scheme: &'a str,
    user: &'a [u8],
    host: &'a [u8],
    port: Option<u16>,
    path: &'a OsStr,
    query: Option<&'a [u8]>,
    fragment: Option<&'a [u8]>,
}
impl Url {
    fn key(&self) -> UrlKey<'_> {
        UrlKey {
            valid: self.valid,
            scheme: &self.scheme,
            user: &self.user,
            host: &self.host,
            port: self.port,
            path: &self.path,
            query: self.query.as_deref(),
            fragment: self.fragment.as_deref(),
        }
    }
}
impl PartialEq for Url {
    fn eq(&self, o: &Self) -> bool {
        self.key() == o.key()
    }
}
impl Eq for Url {}
impl std::hash::Hash for Url {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.key().hash(h)
    }
}
/// A validated local or trash URL. No query/user/remote-host shortcuts.
#[derive(Debug, Clone)]
pub struct FileSystemUrl(Url);
impl FileSystemUrl {
    pub fn new(u: Url) -> io::Result<Self> {
        let p = u.path.as_bytes();
        if !u.valid
            || u.query.is_some()
            || u.fragment.is_some()
            || !u.user.is_empty()
            || u.port.is_some()
            || (!u.host.is_empty() && u.host != b"localhost")
            || !matches!(u.scheme.as_str(), "file" | "trash")
            || !p.starts_with(b"/")
            || p.contains(&0)
        {
            return Err(errno(libc::ENOTSUP));
        }
        if u.scheme == "trash" {
            if p.split(|&c| c == b'/').any(|x| x == b"." || x == b"..") {
                return Err(errno(libc::EINVAL));
            }
            if p != b"/" {
                let id = p[1..].split(|&c| c == b'/').next().unwrap_or_default();
                trash_root_for(id, Path::new("/"), 0)?;
            }
        }
        Ok(Self(u))
    }
    pub fn url(&self) -> &Url {
        &self.0
    }
    pub fn trash_root() -> PathBuf {
        paths::data_home().join("Trash")
    }
    pub fn local_path(&self) -> io::Result<PathBuf> {
        self.resolve(&Self::trash_root(), unsafe { libc::getuid() })
    }
    pub fn resolve(&self, home_trash: &Path, uid: u32) -> io::Result<PathBuf> {
        let u = &self.0;
        if u.is_local_file() {
            return Ok((&u.path).into());
        }
        let raw = &u.path.as_bytes()[1..];
        if raw.is_empty() {
            return Ok(home_trash.join("files"));
        }
        let mut parts = raw.split(|&c| c == b'/');
        let mut dir =
            trash_root_for(parts.next().unwrap_or_default(), home_trash, uid)?.join("files");
        for p in parts.filter(|p| !p.is_empty()) {
            dir.push(OsStr::from_bytes(p))
        }
        Ok(dir)
    }
}
fn trash_root_for(id: &[u8], home: &Path, uid: u32) -> io::Result<PathBuf> {
    if id == b"home" {
        return Ok(home.into());
    }
    let bad = || errno(libc::EINVAL);
    let (kind, hex) = id.split_first().ok_or_else(bad)?;
    if !matches!(kind, b'u' | b's') || hex.is_empty() || hex.len() % 2 != 0 {
        return Err(bad());
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_chunks::<2>().0 {
        let v = |b: u8| match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            _ => None,
        };
        out.push(v(pair[0]).ok_or_else(bad)? * 16 + v(pair[1]).ok_or_else(bad)?)
    }
    if !out.starts_with(b"/")
        || out.contains(&0)
        || (out.len() > 1
            && out[1..]
                .split(|&c| c == b'/')
                .any(|x| x.is_empty() || x == b"." || x == b".."))
    {
        return Err(bad());
    }
    let p = PathBuf::from(OsString::from_vec(out));
    Ok(if *kind == b's' {
        p.join(".Trash").join(uid.to_string())
    } else {
        p.join(format!(".Trash-{uid}"))
    })
}

// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use crate::{FileSystemUrl, Url, linux::*, operations::OperationContext, url::errno};
use lawn_toolkit::base::{mime_detection as mime, paths};
use std::{
    collections::VecDeque,
    ffi::{OsStr, OsString},
    fs::{self, Metadata},
    io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    sync::OnceLock,
};
#[derive(Clone, Debug)]
pub struct FileItem {
    populated: bool,
    url: Url,
    local: PathBuf,
    link: bool,
    exists: bool,
    file: bool,
    dir: bool,
    writable: bool,
    size: u64,
    access: Option<i64>,
    modified: Option<i64>,
    changed: Option<i64>,
    created: Option<i64>,
    mime: OnceLock<String>,
    pub display_name: Option<OsString>,
    pub icon: Option<String>,
    pub target_url: Option<Url>,
    pub original_path: Option<PathBuf>,
    pub deletion_time: Option<i64>,
}
#[derive(Copy, Clone, Debug)]
pub enum FileTime {
    Creation,
    Modification,
    Access,
}
impl Default for FileItem {
    fn default() -> Self {
        Self {
            populated: false,
            url: Url::default(),
            local: PathBuf::new(),
            link: false,
            exists: false,
            file: false,
            dir: false,
            writable: false,
            size: 0,
            access: None,
            modified: None,
            changed: None,
            created: None,
            mime: OnceLock::new(),
            display_name: None,
            icon: None,
            target_url: None,
            original_path: None,
            deletion_time: None,
        }
    }
}
impl FileItem {
    pub fn new(url: Url) -> io::Result<Self> {
        if url.scheme() == "trash" {
            return crate::trash::TrashStore::system().item(url);
        }
        let path = FileSystemUrl::new(url.clone())?.local_path()?;
        Ok(Self::at(url, path))
    }
    pub(crate) fn at(url: Url, local: PathBuf) -> Self {
        let own = fs::symlink_metadata(&local).ok();
        let link = own.as_ref().is_some_and(|s| s.is_symlink());
        let target = if link {
            fs::metadata(&local).ok()
        } else {
            own.clone()
        };
        let st = target.as_ref().or(own.as_ref());
        let ms = |s: i64, n: i64| s * 1000 + n / 1_000_000;
        let writable = target.is_some()
            && (cstr(local.as_os_str())
                .is_ok_and(|p| unsafe { libc::access(p.as_ptr(), libc::W_OK) == 0 })
                || (target.as_ref().is_some_and(Metadata::is_dir)
                    && crate::applications_folder::ApplicationsFolder::default()
                        .needs_helper(&local)));
        Self {
            populated: true,
            url,
            local,
            link,
            exists: target.is_some(),
            file: target.as_ref().is_some_and(Metadata::is_file),
            dir: target.as_ref().is_some_and(Metadata::is_dir),
            writable,
            size: st.map_or(0, Metadata::len),
            access: st.map(|s| ms(s.atime(), s.atime_nsec())),
            modified: st.map(|s| ms(s.mtime(), s.mtime_nsec())),
            changed: st.map(|s| ms(s.ctime(), s.ctime_nsec())),
            created: st
                .and_then(|s| s.created().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64),
            mime: OnceLock::new(),
            display_name: None,
            icon: None,
            target_url: None,
            original_path: None,
            deletion_time: None,
        }
    }
    pub fn is_null(&self) -> bool {
        !self.populated
    }
    pub fn is_local_file(&self) -> bool {
        self.populated && self.url.is_local_file()
    }
    pub fn most_local_url(&self) -> Url {
        Url::from_local_file(&self.local)
    }
    pub fn set_display_name(&mut self, n: impl AsRef<OsStr>) {
        self.populated = true;
        self.display_name = (!n.as_ref().is_empty()).then(|| n.as_ref().to_owned())
    }
    pub fn set_icon_name(&mut self, n: impl AsRef<str>) {
        self.populated = true;
        self.icon = (!n.as_ref().is_empty()).then(|| n.as_ref().to_owned())
    }
    pub fn target_url(&self) -> Url {
        self.target_url.clone().unwrap_or_default()
    }
    pub fn set_target_url(&mut self, u: Url) {
        self.populated = true;
        self.target_url = Some(u)
    }
    pub fn original_path(&self) -> Option<&Path> {
        self.original_path.as_deref()
    }
    pub fn deletion_time(&self) -> Option<i64> {
        self.deletion_time
    }
    pub fn url(&self) -> &Url {
        &self.url
    }
    pub fn local_path(&self) -> &Path {
        &self.local
    }
    pub fn name(&self) -> &OsStr {
        self.url.file_name()
    }
    pub fn text(&self) -> &OsStr {
        self.display_name.as_deref().unwrap_or_else(|| self.name())
    }
    pub fn exists(&self) -> bool {
        self.exists
    }
    pub fn is_file(&self) -> bool {
        self.file
    }
    pub fn is_dir(&self) -> bool {
        self.dir
    }
    pub fn is_link(&self) -> bool {
        self.link
    }
    pub fn is_hidden(&self) -> bool {
        self.name().as_bytes().starts_with(b".")
    }
    pub fn is_writable(&self) -> bool {
        self.writable
    }
    pub fn is_desktop_file(&self) -> bool {
        self.name().as_bytes().ends_with(b".desktop")
    }
    pub fn size(&self) -> u64 {
        self.size
    }
    pub fn time(&self, t: FileTime) -> Option<i64> {
        match t {
            FileTime::Creation => self.created,
            FileTime::Modification => self.modified,
            FileTime::Access => self.access,
        }
    }
    pub fn same_stat(&self, b: &Self) -> bool {
        (self.file || self.dir)
            && (
                self.dir,
                self.file,
                self.link,
                self.size,
                self.modified,
                self.changed,
            ) == (b.dir, b.file, b.link, b.size, b.modified, b.changed)
    }
    pub fn mime_type(&self) -> &str {
        if self.is_null() {
            return "";
        }
        self.mime.get_or_init(|| mime::type_for_file(&self.local))
    }
    pub fn set_mime_type(&mut self, t: String) {
        self.populated = true;
        self.mime = if t.is_empty() {
            OnceLock::new()
        } else {
            OnceLock::from(t)
        }
    }
    pub fn type_description(&self) -> String {
        crate::mime::description(self.mime_type())
    }
    pub fn icon_name(&self) -> String {
        if self.is_null() {
            return String::new();
        }
        self.icon.clone().unwrap_or_else(|| {
            if self.dir {
                standard_folder_icon_name(&self.local)
                    .unwrap_or("folder")
                    .into()
            } else {
                mime::icon_name(self.mime_type())
            }
        })
    }
    pub fn prepare_metadata(&mut self, previous: Option<&Self>) -> bool {
        if self.is_null() {
            return false;
        }
        let mut next = Self::at(self.url.clone(), self.local.clone());
        next.icon = self.icon.clone();
        next.display_name = self.display_name.clone();
        next.target_url = self.target_url.clone();
        next.original_path = self.original_path.clone();
        next.deletion_time = self.deletion_time;
        let kept = previous.filter(|p| p.url == next.url && p.same_stat(&next));
        if let Some(p) = kept {
            next.mime = p.mime.clone();
            next.display_name = p.display_name.clone();
            next.icon = p.icon.clone();
            next.target_url = p.target_url.clone();
        } else {
            next.mime_type();
        }
        *self = next;
        kept.is_some()
    }
}
pub fn standard_folder_icon_name(path: &Path) -> Option<&'static str> {
    use paths::UserDirectory::*;
    use std::collections::HashMap;
    static ICONS: OnceLock<HashMap<PathBuf, &'static str>> = OnceLock::new();
    ICONS
        .get_or_init(|| {
            let mut m = HashMap::new();
            m.insert(paths::home().to_owned(), "folder-home");
            for (kind, icon) in [
                (Desktop, "folder-desktop"),
                (Documents, "folder-documents"),
                (Downloads, "folder-download"),
                (Music, "folder-music"),
                (Pictures, "folder-picture"),
                (Videos, "folder-video"),
                (Templates, "folder-templates"),
                (PublicShare, "folder-publicshare"),
            ] {
                m.entry(paths::user_directory(kind)).or_insert(icon);
            }
            m
        })
        .get(path)
        .copied()
}
pub fn can_move_standard_folder_to(source: &Url, destination: &Url) -> bool {
    let Some(p) = source.to_local_file() else {
        return true;
    };
    if standard_folder_icon_name(&p).is_none() {
        return true;
    }
    p != paths::home() && destination.to_local_file().as_deref() == Some(paths::home())
}
/// Non-following traversal for search and size; ordinary lists follow the folder itself.
pub struct FileEnumerator;
impl FileEnumerator {
    pub fn list(url: &Url, hidden: bool, ctx: &OperationContext<'_>) -> io::Result<Vec<FileItem>> {
        ctx.checkpoint(None)?;
        let fsurl = FileSystemUrl::new(url.clone())?;
        if url.scheme() == "trash" {
            return crate::trash::TrashStore::system().list_url(url, hidden, ctx);
        }
        let p = fsurl.local_path()?;
        Self::list_at(url, &p, hidden, ctx)
    }
    pub(crate) fn list_at(
        url: &Url,
        p: &Path,
        hidden: bool,
        ctx: &OperationContext<'_>,
    ) -> io::Result<Vec<FileItem>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(p)? {
            let e = entry?;
            ctx.checkpoint(Some(p))?;
            let n = e.file_name();
            if hidden || !n.as_bytes().starts_with(b".") {
                out.push(FileItem::at(url.child(&n)?, p.join(n)));
            }
        }
        Ok(out)
    }
    pub fn search(
        url: &Url,
        words: &[&str],
        hidden: bool,
        ctx: &OperationContext<'_>,
        found: impl FnMut(&mut FileItem),
    ) -> io::Result<Vec<FileItem>> {
        let fold = |s: &str| icu_casemap::CaseMapper::new().fold_string(s).into_owned();
        let words: Vec<_> = words.iter().map(|s| fold(s)).collect();
        let store = crate::trash::TrashStore::system();
        Self::search_in(&store, url, &words, hidden, ctx, found)
    }
    pub(crate) fn search_in(
        store: &crate::trash::TrashStore,
        url: &Url,
        words: &[String],
        hidden: bool,
        ctx: &OperationContext<'_>,
        mut found: impl FnMut(&mut FileItem),
    ) -> io::Result<Vec<FileItem>> {
        let fold = |s: &str| icu_casemap::CaseMapper::new().fold_string(s).into_owned();
        let pin = store.pinned_path(url)?;
        let p = pin.display_path();
        let root = dir(pin.as_path(), true)?;
        let mut q = VecDeque::from([(PathBuf::new(), url.clone())]);
        let mut out = Vec::new();
        while let Some((rel, u)) = q.pop_front() {
            ctx.checkpoint(None)?;
            let mut fd = root.try_clone()?;
            let mut ok = true;
            for c in rel.components() {
                match dir(&fdpath(&fd).join(c), true) {
                    Ok(d) => fd = d,
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok || kernel_fs(&fd)? {
                continue;
            }
            let Ok(entries) = fs::read_dir(fdpath(&fd)) else {
                continue;
            };
            for e in entries.filter_map(Result::ok) {
                ctx.checkpoint(None)?;
                let n = e.file_name();
                if !hidden && n.as_bytes().starts_with(b".") {
                    continue;
                }
                let child = u.child(&n)?;
                let r = rel.join(&n);
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    q.push_back((r.clone(), child.clone()))
                }
                let text = fold(&n.to_string_lossy());
                if words.iter().all(|w| text.contains(w)) {
                    let mut i = FileItem::at(child, p.join(r));
                    i.mime_type();
                    found(&mut i);
                    out.push(i)
                }
            }
        }
        Ok(out)
    }
    pub fn size(path: &Path, ctx: &mut OperationContext<'_>) -> io::Result<u64> {
        fn at(p: &Path, display: &Path, c: &mut OperationContext<'_>) -> io::Result<u64> {
            c.checkpoint(Some(display))?;
            let s = fs::symlink_metadata(p)?;
            let mut total = 0u64;
            if s.is_dir() {
                let fd = dir(p, true)?;
                for n in names(&fd)? {
                    total = total
                        .checked_add(at(&fdpath(&fd).join(&n), &display.join(&n), c)?)
                        .ok_or_else(|| errno(libc::EOVERFLOW))?;
                }
            } else if s.is_file() || s.is_symlink() {
                total = s.len();
                if s.is_file() {
                    c.allocated += s.len().min(s.blocks().saturating_mul(512));
                }
                c.advance(total);
            }
            c.files += 1;
            Ok(total)
        }
        at(path, path, ctx)
    }
}

pub fn convert_size(bytes: u64) -> String {
    use lawn_toolkit::base::locale::{DataSizeFormat, Locale};
    Locale::system().formatted_data_size(bytes.min(i64::MAX as u64) as i64, 2, DataSizeFormat::Iec)
}
pub fn supports_moving(items: &[FileItem]) -> bool {
    !items.is_empty()
        && items.iter().all(|i| {
            !i.is_null()
                && i.local_path()
                    .parent()
                    .is_some_and(crate::operations::LocalFileSystem::can_change)
        })
}
pub fn supports_deleting(items: &[FileItem]) -> bool {
    supports_moving(items)
}

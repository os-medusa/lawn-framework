// SPDX-License-Identifier: BSD-3-Clause
//! Material preference compatibility with Lawn Dock 57472a4:
//! src/preferences.rs, src/material.rs and src/lib.rs. This is the single
//! fixed Lawn document and its shared stable pins.lock, not a migration
//! or a renderer API. The default build has no writer entry point.
//!
//! Callers supply an explicit absolute XDG configuration root. No ambient
//! paths, other desktop configuration, or default-pin import are consulted.
use rustix::{
    fs::{self, Mode, OFlags},
    io::Errno,
    process::getuid,
};
use std::{
    fs::File,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Component, Path},
};
use toml_edit::{DocumentMut, Item};

const DIRECTORY: &str = "medusium";
const FILE_NAME: &str = "ru.medusium.lawn.Dock.toml";
const MAX_DOCUMENT_BYTES: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MaterialPreset {
    #[default]
    Glass,
    Frosted,
    Solid,
}
impl MaterialPreset {
    pub const ALL: [Self; 3] = [Self::Glass, Self::Frosted, Self::Solid];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Glass => "glass",
            Self::Frosted => "frosted",
            Self::Solid => "solid",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.name() == name)
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn owner_only(file: &File, directory: bool) -> io::Result<()> {
    let metadata = file.metadata()?;
    let correct_kind = if directory {
        metadata.is_dir()
    } else {
        metadata.is_file() && metadata.nlink() == 1
    };
    if !correct_kind || metadata.uid() != getuid().as_raw() || metadata.mode() & 0o022 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Lawn preferences require an ordinary user-owned directory/file",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum DirectoryAccess {
    Read,
    #[cfg(feature = "dock-material-write")]
    Create,
}

const DIRECTORY_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

fn open_child_directory(
    dir: &File,
    name: &std::ffi::OsStr,
    access: DirectoryAccess,
) -> io::Result<File> {
    match (
        fs::openat(dir, name, DIRECTORY_FLAGS, Mode::empty()),
        access,
    ) {
        (Ok(fd), _) => Ok(fd.into()),
        #[cfg(feature = "dock-material-write")]
        (Err(Errno::NOENT), DirectoryAccess::Create) => {
            owner_only(dir, true)?;
            match fs::mkdirat(dir, name, Mode::RWXU) {
                Ok(()) | Err(Errno::EXIST) => (),
                Err(error) => return Err(error.into()),
            }
            Ok(fs::openat(dir, name, DIRECTORY_FLAGS, Mode::empty())?.into())
        }
        (Err(error), _) => Err(error.into()),
    }
}

fn config_directory(root: &Path, access: DirectoryAccess) -> io::Result<File> {
    if !root.is_absolute()
        || root
            .components()
            .any(|part| !matches!(part, Component::RootDir | Component::Normal(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "An absolute configuration root without parent traversal is required",
        ));
    }
    // Walk the explicit root without following symlinks. A cooperative
    // writer creates missing directories only under a user-owned directory.
    let mut dir: File = fs::open("/", DIRECTORY_FLAGS, Mode::empty())?.into();
    for part in root.components() {
        if let Component::Normal(name) = part {
            dir = open_child_directory(&dir, name, access)?;
        }
    }
    owner_only(&dir, true)?;
    let preferences = open_child_directory(&dir, DIRECTORY.as_ref(), access)?;
    owner_only(&preferences, true)?;
    Ok(preferences)
}

fn document(dir: &File) -> io::Result<DocumentMut> {
    let file: File = match fs::openat(
        dir,
        FILE_NAME,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    ) {
        Ok(fd) => fd.into(),
        Err(Errno::NOENT) => return Ok(DocumentMut::new()),
        Err(error) => return Err(error.into()),
    };
    owner_only(&file, false)?;
    if file.metadata()?.len() > MAX_DOCUMENT_BYTES {
        return Err(invalid("Lawn Dock preferences are too large"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_DOCUMENT_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err(invalid("Lawn Dock preferences are too large"));
    }
    let text = std::str::from_utf8(&bytes).map_err(|e| invalid(e.to_string()))?;
    text.parse()
        .map_err(|e: toml_edit::TomlError| invalid(e.to_string()))
}

fn material(doc: &DocumentMut) -> io::Result<MaterialPreset> {
    let Some(dock) = doc.get("dock") else {
        return Ok(MaterialPreset::default());
    };
    let dock = dock
        .as_table_like()
        .ok_or_else(|| invalid("dock must be a table"))?;
    let bad = |key| invalid(format!("invalid dock.{key}"));
    // Preserve the legacy --material query's DockPrefs validation. A
    // malformed recognised field is not silently repaired by reading material.
    for (key, low, high) in [
        ("icon_size", 1, 128),
        ("magnified_icon_size", 0, 128),
        ("edge_margins", 0, 128),
    ] {
        if dock
            .get(key)
            .is_some_and(|v| !v.as_integer().is_some_and(|n| (low..=high).contains(&n)))
        {
            return Err(bad(key));
        }
    }
    for (key, values) in [
        ("direction", &["left", "bottom", "right"][..]),
        ("style", &["floating", "docked"][..]),
        (
            "visibility",
            &["always-show", "always-hide", "intellihide"][..],
        ),
        ("overview", &["keep-visible", "hide"][..]),
    ] {
        if dock
            .get(key)
            .is_some_and(|v| !v.as_str().is_some_and(|s| values.contains(&s)))
        {
            return Err(bad(key));
        }
    }
    if dock.get("glass_tint").is_some_and(|v| {
        !v.as_float()
            .or_else(|| v.as_integer().map(|n| n as f64))
            .is_some_and(|n| (0.0..=1.0).contains(&n))
    }) {
        return Err(bad("glass_tint"));
    }
    if dock
        .get("minimized_area")
        .is_some_and(|v| v.as_bool().is_none())
    {
        return Err(bad("minimized_area"));
    }
    dock.get("material")
        .map_or(Ok(MaterialPreset::default()), |v| {
            v.as_str()
                .and_then(MaterialPreset::parse)
                .ok_or_else(|| bad("material"))
        })
}

/// Read only the canonical Lawn Dock preferences. Missing configuration
/// yields the legacy Glass default; this never creates a directory or lock.
pub fn read_material(config_root: &Path) -> io::Result<MaterialPreset> {
    match config_directory(config_root, DirectoryAccess::Read) {
        Ok(dir) => material(&document(&dir)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(MaterialPreset::default()),
        Err(error) => Err(error),
    }
}

#[cfg(feature = "dock-material-write")]
mod writer {
    use super::*;
    use rustix::fs::AtFlags;
    use std::{
        io::Write,
        sync::atomic::{AtomicU64, Ordering},
    };

    // The legacy Dock pin editor and material command both use this exact
    // persistent filename and std File::lock(). Never lock the replaced TOML.
    const LOCK_NAME: &str = "pins.lock";
    const PRIVATE_FILE: Mode = Mode::RUSR.union(Mode::WUSR);
    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn lock(dir: &File) -> io::Result<File> {
        let file: File = fs::openat(
            dir,
            LOCK_NAME,
            OFlags::CREATE | OFlags::RDWR | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            PRIVATE_FILE,
        )?
        .into();
        owner_only(&file, false)?;
        file.lock()?;
        Ok(file)
    }

    fn write_document(dir: &File, doc: &DocumentMut) -> io::Result<()> {
        let text = doc.to_string();
        if text.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(invalid("Lawn Dock preferences are too large"));
        }
        let name = format!(
            ".pins-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let mut file: File = fs::openat(
            dir,
            name.as_str(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            PRIVATE_FILE,
        )?
        .into();
        let result = (|| {
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            fs::renameat(dir, name.as_str(), dir, FILE_NAME)?;
            dir.sync_all()
        })();
        if result.is_err() {
            let _ = fs::unlinkat(dir, name.as_str(), AtFlags::empty());
        }
        result
    }

    /// Future owner handoff only. Same cooperative lock and atomic replacement
    /// as the original Dock; no duplicate production route is enabled here.
    /// Changes only dock.material; other keys and pins remain in the document.
    /// Like the legacy setter, this can replace an invalid material value,
    /// but refuses malformed TOML or a non-table dock. A post-rename fsync
    /// failure cannot promise that the replacement did not happen.
    pub fn set_material(config_root: &Path, preset: MaterialPreset) -> io::Result<()> {
        let dir = config_directory(config_root, DirectoryAccess::Create)?;
        let _lock = lock(&dir)?;
        let mut doc = document(&dir)?;
        if !doc.contains_key("dock") {
            doc["dock"] = Item::Table(toml_edit::Table::new());
        }
        let dock = doc["dock"]
            .as_table_like_mut()
            .ok_or_else(|| invalid("dock must be a table"))?;
        if dock.get("material").and_then(Item::as_str) == Some(preset.name()) {
            return Ok(());
        }
        // Keep existing material value decor (including inline comments)
        // when possible, instead of replacing the entire surrounding table.
        if let Some(value) = dock.get_mut("material").and_then(Item::as_value_mut) {
            let decor = value.decor().clone();
            *value = toml_edit::Value::from(preset.name());
            *value.decor_mut() = decor;
        } else {
            dock.insert("material", toml_edit::value(preset.name()));
        }
        write_document(&dir, &doc)
    }
}
#[cfg(feature = "dock-material-write")]
pub use writer::set_material;

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, path::PathBuf};
    use tempfile::TempDir;

    fn file(root: &Path) -> PathBuf {
        root.join(DIRECTORY).join(FILE_NAME)
    }
    fn fixture(root: &Path, contents: &str) {
        fs::create_dir_all(root.join(DIRECTORY)).unwrap();
        fs::write(file(root), contents).unwrap();
    }

    #[test]
    fn missing_read_never_creates_path_or_lock() {
        let tmp = TempDir::new().unwrap();
        let absent = tmp.path().join("xdg");
        assert_eq!(read_material(&absent).unwrap(), MaterialPreset::Glass);
        assert!(!absent.exists());
        assert_eq!(read_material(tmp.path()).unwrap(), MaterialPreset::Glass);
        assert!(!tmp.path().join(DIRECTORY).exists());
    }

    #[test]
    fn material_defaults_and_known_dock_validation_match_legacy() {
        let tmp = TempDir::new().unwrap();
        fixture(tmp.path(), "pinned = []\n[dock]\nunknown = 42\n");
        assert_eq!(read_material(tmp.path()).unwrap(), MaterialPreset::Glass);
        for preset in MaterialPreset::ALL {
            fixture(
                tmp.path(),
                &format!("[dock]\nmaterial = '{}'\n", preset.name()),
            );
            assert_eq!(read_material(tmp.path()).unwrap(), preset);
        }
        for bad in [
            "dock = 1",
            "[dock]\nmaterial='unknown'",
            "[dock]\nicon_size=0",
            "[dock]\ndirection='up'",
            "[dock]\nminimized_area=1",
            "[dock]\nglass_tint=2.0",
            "[dock\n",
        ] {
            fixture(tmp.path(), bad);
            assert!(read_material(tmp.path()).is_err(), "{bad}");
        }
    }

    #[test]
    fn former_desktop_and_old_pin_paths_are_not_preference_sources() {
        let tmp = TempDir::new().unwrap();
        let other_desktop = tmp.path().join("cutefishos");
        let old_pins = tmp.path().join("lawn-dock");
        fs::create_dir_all(&other_desktop).unwrap();
        fs::create_dir_all(&old_pins).unwrap();
        let foreign = other_desktop.join("dock.conf");
        fs::write(&foreign, "foreign fixture; never parse").unwrap();
        fs::write(old_pins.join("pins"), "old.desktop").unwrap();
        assert_eq!(read_material(tmp.path()).unwrap(), MaterialPreset::Glass);
        assert!(!tmp.path().join(DIRECTORY).exists());
        assert_eq!(
            fs::read_to_string(foreign).unwrap(),
            "foreign fixture; never parse"
        );
    }

    #[test]
    fn refuses_symlink_or_nonregular_document_and_parent_traversal() {
        let tmp = TempDir::new().unwrap();
        let elsewhere = tmp.path().join("elsewhere");
        fs::write(&elsewhere, "[dock]\nmaterial='solid'").unwrap();
        fs::create_dir_all(tmp.path().join(DIRECTORY)).unwrap();
        symlink(&elsewhere, file(tmp.path())).unwrap();
        assert!(read_material(tmp.path()).is_err());
        fs::remove_file(file(tmp.path())).unwrap();
        fs::create_dir(file(tmp.path())).unwrap();
        assert!(read_material(tmp.path()).is_err());
        assert!(read_material(&tmp.path().join("..")).is_err());
        assert!(read_material(Path::new("relative")).is_err());
    }

    #[cfg(feature = "dock-material-write")]
    mod write_tests {
        use super::*;
        use std::{io::Write, os::unix::fs::MetadataExt, sync::mpsc, time::Duration};

        #[test]
        fn changes_only_material_preserving_pins_unknown_and_comments() {
            let tmp = TempDir::new().unwrap();
            let old = "# preferences\npinned=['org.example.App.desktop']\n[unknown]\nkeep=7\n[dock]\n# preserve\nmaterial='glass' # user note\nicon_size=56\n";
            fixture(tmp.path(), old);
            set_material(tmp.path(), MaterialPreset::Frosted).unwrap();
            let text = fs::read_to_string(file(tmp.path())).unwrap();
            for unchanged in [
                "# preferences",
                "pinned=['org.example.App.desktop']",
                "[unknown]\nkeep=7",
                "# preserve",
                "# user note",
                "icon_size=56",
            ] {
                assert!(text.contains(unchanged), "{text}");
            }
            assert_eq!(read_material(tmp.path()).unwrap(), MaterialPreset::Frosted);
            assert_eq!(
                fs::metadata(file(tmp.path())).unwrap().mode() & 0o777,
                0o600
            );
            let inode = fs::metadata(file(tmp.path())).unwrap().ino();
            set_material(tmp.path(), MaterialPreset::Frosted).unwrap();
            assert_eq!(fs::read_to_string(file(tmp.path())).unwrap(), text);
            assert_eq!(fs::metadata(file(tmp.path())).unwrap().ino(), inode);
        }

        #[test]
        fn first_explicit_write_creates_only_fixed_lawn_document_and_lock() {
            let tmp = TempDir::new().unwrap();
            let root = tmp.path().join("xdg");
            set_material(&root, MaterialPreset::Solid).unwrap();
            assert_eq!(read_material(&root).unwrap(), MaterialPreset::Solid);
            let names: std::collections::BTreeSet<_> = fs::read_dir(root.join(DIRECTORY))
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            assert_eq!(
                names,
                ["pins.lock".into(), FILE_NAME.into()].into_iter().collect()
            );
        }

        #[test]
        fn inline_table_compatible_edit_does_not_import_old_pins() {
            let tmp = TempDir::new().unwrap();
            let old_pins = tmp.path().join("lawn-dock");
            fs::create_dir_all(&old_pins).unwrap();
            fs::write(old_pins.join("pins"), "old.desktop").unwrap();
            fixture(
                tmp.path(),
                "pinned=[]\ndock={material='broken', icon_size=38, unknown='keep'}\n",
            );
            assert!(read_material(tmp.path()).is_err());
            set_material(tmp.path(), MaterialPreset::Solid).unwrap();
            let text = fs::read_to_string(file(tmp.path())).unwrap();
            let doc: DocumentMut = text.parse().unwrap();
            assert_eq!(doc["dock"]["unknown"].as_str(), Some("keep"));
            assert_eq!(doc["dock"]["icon_size"].as_integer(), Some(38));
            assert!(doc["pinned"].as_array().unwrap().is_empty());
            assert_eq!(read_material(tmp.path()).unwrap(), MaterialPreset::Solid);
            assert_eq!(
                fs::read_to_string(old_pins.join("pins")).unwrap(),
                "old.desktop"
            );
        }

        #[test]
        fn same_canonical_lock_serializes_with_existing_pin_writer() {
            let tmp = TempDir::new().unwrap();
            fixture(
                tmp.path(),
                "pinned=['old.desktop']\n[dock]\nmaterial='glass'\n",
            );
            let lock = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(tmp.path().join(DIRECTORY).join("pins.lock"))
                .unwrap();
            lock.lock().unwrap();
            let root = tmp.path().to_owned();
            let (started_tx, started_rx) = mpsc::channel();
            let (done_tx, done_rx) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                started_tx.send(()).unwrap();
                let result = set_material(&root, MaterialPreset::Solid);
                done_tx.send(result).unwrap();
            });
            started_rx.recv().unwrap();
            assert!(matches!(
                done_rx.recv_timeout(Duration::from_millis(50)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ));
            // Existing cooperative pin writer replaces the exact document
            // while holding its own stable lock.
            let pending = tmp.path().join(DIRECTORY).join(".legacy-fixture");
            let mut replacement = File::create(&pending).unwrap();
            replacement
                .write_all(b"pinned=['new.desktop']\n[dock]\nmaterial='glass'\n")
                .unwrap();
            replacement.sync_all().unwrap();
            fs::rename(pending, file(tmp.path())).unwrap();
            drop(lock);
            done_rx
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .unwrap();
            worker.join().unwrap();
            let data = fs::read_to_string(file(tmp.path())).unwrap();
            assert!(data.contains("pinned=['new.desktop']"));
            assert_eq!(read_material(tmp.path()).unwrap(), MaterialPreset::Solid);
        }

        #[test]
        fn invalid_documents_and_symlink_lock_never_replace_data() {
            let tmp = TempDir::new().unwrap();
            for bad in ["[dock", "dock = 1"] {
                fixture(tmp.path(), bad);
                assert!(set_material(tmp.path(), MaterialPreset::Solid).is_err());
                assert_eq!(fs::read_to_string(file(tmp.path())).unwrap(), bad);
            }
            fixture(tmp.path(), "[dock]\nmaterial='glass'\n");
            let lock = tmp.path().join(DIRECTORY).join("pins.lock");
            fs::remove_file(&lock).unwrap();
            let unrelated = tmp.path().join("unrelated");
            fs::write(&unrelated, "leave unchanged").unwrap();
            symlink(&unrelated, lock).unwrap();
            assert!(set_material(tmp.path(), MaterialPreset::Solid).is_err());
            assert_eq!(fs::read_to_string(&unrelated).unwrap(), "leave unchanged");
            assert_eq!(read_material(tmp.path()).unwrap(), MaterialPreset::Glass);
        }
    }
}

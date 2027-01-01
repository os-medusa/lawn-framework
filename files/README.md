# Lawn Files

Linux file services for Medusa OS. This is a Rust API port of CutefishFiles, not a C++ ABI shim, a graphical file manager, or a privileged service. It runs without opening a window. Use it for listings, search, operations with progress, trash, volumes and thumbnail dispatch.

| Need | API |
| --- | --- |
| Work with an arbitrary Unix filename, including non-UTF-8 bytes | `FilePath`, `Url`, `FileSystemUrl` |
| List once or obtain metadata | `listing::{FileEnumerator, FileItem}` |
| Keep a directory view current; show search results incrementally | `model::{DirectoryLister, DirectoryModel}` on a Lawn Toolkit `EventLoop` |
| Copy, move, link, rename, create or remove | `operations::{LocalFileSystem, OperationContext, ConflictPolicy}` |
| Asynchronously manage progress, conflicts, cancel and undo/redo | [`task::{Task, TaskController}`](docs/task.md) |
| List, restore or empty user/volume trash; watch for changes | `trash::TrashStore`, `trash_monitor::TrashMonitor` |
| Observe drives and issue UDisks requests | [`volume::VolumeManager`](docs/volume.md) |
| Detect and describe MIME types | [`mime`](docs/mime-contract.md) |
| Render previews | [`thumbnails::ThumbnailCache`](THUMBNAILS.md) |

Synchronous listing, without activating a service:

```rust
use lawn_files::{Url, listing::FileEnumerator, operations::OperationContext};
use std::{io, path::Path};

fn names(folder: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    let url = Url::from_local_file(folder);
    Ok(FileEnumerator::list(&url, false, &OperationContext::default())?
        .into_iter().map(|item| item.name().to_owned()).collect())
}
```

**Build and test.** From the workspace root with access to the pinned Lawn Toolkit checkout, Linux development headers and ICU4C available to pkg-config:

```sh
cargo generate-lockfile # first checkout only; preserve an existing release lock
cargo test --locked -p lawn-files --all-targets
cargo clippy --locked -p lawn-files --all-targets -- -D warnings
```

Font previews are opt-in with `--features font-previews`. They do not open a display; unsupported font families and the current cache limitations are described in THUMBNAILS.md. The default file service does not enable the GPUI dependency graph.

The default D-Bus tests launch a private test daemon. In a sandbox that forbids binding Unix sockets, run `LAWN_TEST_PEER=1 cargo test --locked -p lawn-files --all-targets` for the in-process zbus transport. Tests require a writable temporary directory; some use an existing second temporary filesystem at `/dev/shm`, and Linux inotify/extents. They do not create mounts or use a real UDisks, administrator, media or Bluetooth service. The PDF end-to-end test, pinned-Toolkit MIME mismatches, and physical-device limits are reported separately; ignored does not mean passed. See [thumbnail test instructions](THUMBNAILS.md).

**Compatibility.** [Module map](docs/upstream-modules.tsv), [91 original test scenarios](docs/upstream-tests.tsv) and [filesystem limits](docs/files-safety.md). Source baseline: [Cutefish Framework 9c61873](https://github.com/cutefishos/cutefish-framework/tree/9c61873bfd63350b4d37955f367f7a102866e289/files); Toolkit baseline: `05facb22b33c24c1bb4f5f166d25b420b448a989`. Toolkit owns event delivery, file watches, D-Bus primitives, MIME matching and native thumbnail caching. Files does not shadow those implementations.

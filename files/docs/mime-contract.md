# MIME contract regression evidence

Source: Cutefish Framework `9c61873bfd63350b4d37955f367f7a102866e289`;
pinned Lawn Toolkit `05facb22b33c24c1bb4f5f166d25b420b448a989`.
Framework delegates MIME detection, icon lookup, aliases and inheritance to
Lawn Toolkit. No substitute detector, application-specific filename exceptions,
or changed golden expectations are introduced by these tests.

| Upstream test | Rust path | Result |
| --- | --- | --- |
| `FilesTest.SniffsTypesByNameAndContents` (files/tests/files_test.cpp:1587) | `tests/mime_regressions.rs::upstream_sniffs_types_by_name_and_contents`, `upstream_ambiguous_callgrind_text_man_page`, `upstream_longest_compressed_tar_suffix` | Partial: all 22 original inputs and expected types present; 20 match, 2 blocked at the pinned Toolkit |
| `FilesTest.TypeDescriptionsAndIcons` (files/tests/files_test.cpp:2469) | `tests/mime_regressions.rs::upstream_type_descriptions_and_icons` | Pass: text and folder metadata, English descriptions, text/folder/home icons, alias, inheritance and directory detection |
| `MimeSnifferTest.LocalDirectoryDeletesSystemGlobs` (files/tests/mime_sniffer_test.cpp:33) | `tests/mime_regressions.rs::upstream_local_directory_adds_globs_and_magic`, `upstream_local_directory_deletes_system_globs`, plus the existing `tests/mime_contract.rs::user_directory_deletes_system_globs` | Partial: all 11 original samples plus canonical-name/deletion assertions; 7 match, 4 blocked. Toolkit ignores `__NOGLOBS__`. |

The first test uses the first 20,000 bytes of the test executable (as in the
original), the 376-byte transport stream, exact Unicode filename, and all
other original contents. Both explicit Toolkit detection with isolated
user data directories and public Framework API must match the original
golden types. The only external data used is the read-only installed
shared-mime-info database. The description checks use explicit English
locale and directories; on English and C system locales the public
localized results must also match. The home icon test only looks at the
account home directory metadata, never directory entries or contents.
All generated sample files and user MIME overlay paths are temporary.
The pinned Toolkit global MIME functions derive their directories from
account paths, not XDG_DATA_HOME; no account paths are changed to simulate
an override. The isolated checks use Toolkit's supported explicit
`Detection::load` and `Database::load` APIs.

## Exact mismatches observed on the cloud build host

| Sample | Original expectation | Toolkit and Framework observed | Reason in source |
| --- | --- | --- | --- |
| `callgrind.out.1`, bytes `events: Ir\n` | `application/x-troff-man` | `application/x-kcachegrind` | Original `Database::findByData` supplies a fallback `text/plain` MIME with accuracy 5, allowing the text/troff candidate to be chosen; Toolkit `Detection::type_for_file` resolves ambiguous names only against a magic match (not the fallback text/plain classification), before choosing the best/longest glob. |
| `archive.tar.gz`, bytes `1f 8b` | `application/x-compressed-tar` | `application/gzip` | Original cache suffix-tree matching selects the deeper suffix before a shorter suffix. Toolkit accumulates every match; the short `*.gz` hit survives and the gzip magic/parent match can win before the more specific `*.tar.gz` candidate. |

Both mismatches retain separate ignored **strict original assertions**. When
run with `--ignored` both failed for exactly the types in the table. They
must be re-enabled when the dependency contract is resolved, not replaced
with assertions accepting the current wrong types. The left-over gaps are
in shared Toolkit detection policy and user-glob deletion. The Framework
does not fork or duplicate that code.

## User-directory overrides

The complete original XML package is compiled by `update-mime-database` in
a temporary MIME directory; no installed user or system MIME directory is
changed. The seven passing inputs retain the original names, bytes and
expectations, and the canonical name of the synthetic registered MIME type
is verified. The original strict deleted-Makefile assertion is retained.

| Sample | Original | Observed |
| --- | --- | --- |
| `Makefile` | `text/plain` | `text/x-makefile` |
| `GNUmakefile` | `text/plain` | `text/x-makefile` |
| `function.m` | `text/x-objcsrc` | `text/x-matlab` |
| `libsample.so.6` (four-byte ELF prefix) | `application/x-troff-man` | `application/x-sharedlib` |

The first three are user deletion failures: the pinned Toolkit skips
`__NOGLOBS__` entries without removing lower-priority globs. For the last
case, the installed database includes both `*.so.[0-9]*` (weight 60) and
`*.[1-9]` (weight 50); its exact original short-prefix expectation is not
met. No change to the shared matching policy is attempted in Framework.
A single ignored test retains all four unsupported override cases and
the negative Makefile assertion. The original minimal blocked sentinel in
`tests/mime_contract.rs` remains unchanged.

## Reproduction

With shared-mime-info and the native ICU SDK available:

```sh
cargo test --locked -p lawn-files --test mime_regressions -- --nocapture
# 3 passed, 0 failed, 3 ignored (20 filename fixtures, complete
# metadata/description contract, 7 user override fixtures)

cargo test --locked -p lawn-files --test mime_regressions -- --ignored --nocapture
# Expected nonzero on this pinned Toolkit: 3 failed tests, showing all six
# exact filename/override differences.
```

The original references were `files/mime_sniffer.cpp` (cache glob and
fallback content matching) and Toolkit `src/base/mime_detection.rs`
(`Detection::load`, `match_globs`, and `type_for_file`).

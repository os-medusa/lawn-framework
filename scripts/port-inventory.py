#!/usr/bin/env python3
# SPDX-License-Identifier: BSD-3-Clause
"""Regenerate the human-readable matrix against the pinned upstream checkout."""
import argparse
from collections import defaultdict
import csv
from pathlib import Path
import re
import subprocess

UPSTREAM = "9c61873bfd63350b4d37955f367f7a102866e289"
TOOLKIT = "05facb22b33c24c1bb4f5f166d25b420b448a989"
ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(__doc__)
p.add_argument("upstream", type=Path)
p.add_argument("--check", action="store_true")
args = p.parse_args()
def git(*arguments):
    return subprocess.check_output(["git", "-C", args.upstream, *arguments]).decode()
if git("rev-parse", "HEAD").strip() != UPSTREAM:
    raise SystemExit("Upstream must be at " + UPSTREAM)
files = git("ls-tree", "-r", "--name-only", UPSTREAM).splitlines()
tests = defaultdict(list)
modules = defaultdict(list)
other = []
for file in files:
    f=Path(file)
    if f.parts[0] not in ("common","clients","files","pdf"):
        continue
    if "tests" in f.parts and f.name.endswith("_test.cpp"):
        # Read committed content, not a potentially modified working tree.
        source=git("show", UPSTREAM+":"+file)
        matches=re.findall(r"(?m)^\s*(?:TEST|TEST_F|TEST_P)\s*\(\s*(\w+)\s*,\s*(\w+)\s*\)", source)
        tests[file]=[a+"."+b for a,b in matches]
    elif "tests" not in f.parts and f.suffix in (".h",".cpp"):
        modules[f.with_suffix("").as_posix()].append(f.name)
    else:
        other.append(file)
records={}
with (ROOT/"docs"/"coverage.tsv").open() as fin:
    for r in csv.DictReader(fin,delimiter="\t"):
        k=r["upstream key"]
        if k in records: raise SystemExit("duplicate key: "+k)
        records[k]=(r["status"],r["evidence"])
md = ["# Port status", "",
      f"[Upstream snapshot](https://github.com/cutefishos/cutefish-framework/tree/{UPSTREAM}) · [Lawn Toolkit snapshot](https://github.com/os-medusa/lawn-toolkit/tree/{TOOLKIT})",
      "", "This is a Rust port, not a binary-compatible C++ library. A green build is not a claim of behavioral parity. An upstream test is marked verified only when a corresponding Rust test has actually run, not merely when a similarly named test exists. Not verified includes unfinished local drafts.", "",
      "## Shared base and known boundaries","",
      "* Use Lawn Toolkit’s existing D-Bus, signals, event loop, file/MIME, settings, image and gettext APIs. No replacement toolkit is distributed here.",
      "* The original gettext domain is `cutefish-framework`. All 23 upstream .po catalogs and the .pot are preserved, not renamed.",
      "* Files thumbnails must preserve external XDG thumbnailer fallback, cache keys, freshness and failures. The pinned Toolkit’s high-level decode-on-demand interface does not expose independent cache lookup/store or a generator callback; decoding a non-image first can record a failure before a PDF generator runs. Do not add a duplicate cache or count this as ported without real descriptor/fixture tests.",
      "* The PDF backend requires genuine PDFium. Decoder support, system font lookup, encrypted documents and headless thumbnailer integration need separate original test evidence; neither an arbitrary PDF renderer nor a newer PDFium build alone establishes parity.",
      "", "## Source modules", "",
      "| Upstream module | Paired header/source | Status | Evidence or gap |", "|---|---|---|---|"]
all_keys=set()
def cells(k,default):
    all_keys.add(k)
    state,evidence=records.get(k,("Not verified",default))
    return state.replace("|","\\|"),evidence.replace("|","\\|")
for k,names in sorted(modules.items()):
    status,evidence=cells(k,"No verified Rust equivalent recorded.")
    md.append(f"| `{k}` | {', '.join(names)} | {status} | {evidence} |")
md+=["","## Original tests","",f"{len(tests)} source test files, {sum(map(len,tests.values()))} named cases.", ""]
for file,cases in sorted(tests.items()):
    md += [f"### `{file}`","", "| Original case | Status | Rust test / evidence |","|---|---|---|"]
    for name in cases:
        status,evidence=cells(file+"::"+name,"Not run as a corresponding Rust regression.")
        md.append(f"| `{name}` | {status} | {evidence} |")
    md.append("")
md+=["## Build files, descriptors and test fixtures","", "Upstream inputs retained in the inventory even when Cargo replaces CMake or an isolated fixture replaces a system service.",""]
for file in sorted(other):
    status,evidence=cells(file,"No packaging/fixture parity recorded.")
    md.append(f"* `{file}`: {status}. {evidence}")
unknown=records.keys()-all_keys
if unknown: raise SystemExit("Unknown key: "+", ".join(sorted(unknown)))
rendered="\n".join(md)+"\n"
dest=ROOT/"docs"/"port-status.md"
if args.check:
    if rendered!=dest.read_text(): raise SystemExit("Inventory is stale")
else:
    dest.write_text(rendered)

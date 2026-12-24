#!/bin/sh
# SPDX-License-Identifier: BSD-3-Clause
# Stage MO files for packaging: no writes to the host locale directory.
set -eu
if [ "$#" -ne 1 ] || [ -z "$1" ]; then
  echo 'usage: compile-catalogs.sh OUT_LOCALE_DIR' >&2
  exit 2
fi
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
for po in "$root"/po/*.po; do
  language=$(basename "$po" .po)
  dir=$1/$language/LC_MESSAGES
  mkdir -p "$dir"
  msgfmt --check-format -o "$dir/cutefish-framework.mo" "$po"
done

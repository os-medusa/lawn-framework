#!/usr/bin/env bash
# SPDX-License-Identifier: BSD-3-Clause
# Explicit CI fixture preparation. No installation; cargo test never fetches.
set -euo pipefail
out=${1:?usage: fetch-thumbnail-fonts.sh OUTPUT-DIRECTORY}
mkdir -p -- "$out"
tmp=$(mktemp -d)
trap 'rm -f -- "$tmp/package.deb" "$tmp/font"; rmdir -- "$tmp"' EXIT
digest() { [[ $(sha256sum -- "$1" | cut -d' ' -f1) == "$2" ]]; }
fetch() {
  local url=$1 pkg_hash=$2 member=$3 font_hash=$4 name=${3##*/}
  if [[ -e "$out/$name" ]]; then
    digest "$out/$name" "$font_hash" || { echo "Wrong existing fixture: $name" >&2; exit 1; }
    return
  fi
  curl --fail --location --silent --show-error --retry 2 --proto '=https' \
    "https://deb.debian.org/debian/$url" -o "$tmp/package.deb"
  digest "$tmp/package.deb" "$pkg_hash" || { echo "Wrong package: $url" >&2; exit 1; }
  dpkg-deb --fsys-tarfile "$tmp/package.deb" | tar -xO -f - "$member" > "$tmp/font"
  digest "$tmp/font" "$font_hash" || { echo "Wrong font: $name" >&2; exit 1; }
  install -m644 "$tmp/font" "$out/$name"
}
fetch pool/main/f/fonts-dejavu/fonts-dejavu-core_2.37-8_all.deb \
  86635b3d25b3655fc11cb3ecc3af59f0bf19643b02b94f2de48bd10253cdba12 \
  ./usr/share/fonts/truetype/dejavu/DejaVuSans.ttf \
  57f73e11f51999432bf7ab22ce55b6f945d5eca1bf824404cfa9ec2e3718c84e
fetch pool/main/f/fonts-noto/fonts-noto-core_20201225-2_all.deb \
  97978d09b68445fcf85342b106cd2e812d7813e3d5626f9884a5f344c3a55973 \
  ./usr/share/fonts/truetype/noto/NotoNaskhArabic-Regular.ttf \
  8c67eaa2f0086872628fc3f7f760386f83c8be5c5e9a1ba3a38891237b2ac7cb

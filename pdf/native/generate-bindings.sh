#!/bin/sh
# SPDX-License-Identifier: BSD-3-Clause
# Run with the checkout of Chromium 8158 / bindgen-cli 0.71.1.
set -eu
cd "$(dirname "$0")"
: "${PDFIUM_SOURCE_DIR:?Supply the pinned PDFium checkout directory}"
if [ -e "$PDFIUM_SOURCE_DIR/.git" ]; then
  test "$(git -C "$PDFIUM_SOURCE_DIR" rev-parse HEAD)" = 99da130a26ad610843d041a509efd8ea68cc05b7
fi
(cd "$PDFIUM_SOURCE_DIR" && sha256sum -c "$OLDPWD/header-sha256.txt")
bindgen wrapper.h --allowlist-function "$(paste -sd '|' functions.txt)" --allowlist-var 'FPDF_(ERR_PASSWORD|ANNOT|RENDER_DONE|RENDER_TOBECONTINUED|MATCHCASE)|FPDFBitmap_BGRA|PDFACTION_(GOTO|URI)|FXFONT_.*' --raw-line '// SPDX-FileCopyrightText: 2014, 2017 The PDFium Authors' --raw-line '// SPDX-FileCopyrightText: 2014 Foxit Software Inc.' --raw-line '// SPDX-License-Identifier: BSD-3-Clause' --raw-line '// Generated from the pinned PDFium public headers; see native/PDFium-LICENSE.' --dynamic-loading Api --dynamic-link-require-all --wrap-unsafe-ops --no-doc-comments --with-derive-default --rust-edition 2021 --output ../src/ffi.rs -- "-I$PDFIUM_SOURCE_DIR"

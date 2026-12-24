#!/bin/sh
# SPDX-License-Identifier: BSD-3-Clause
set -eu
cd "$(dirname "$0")"
bindgen fontconfig.h --allowlist-function 'Fc(Pattern(Create|Destroy|AddString|AddInteger|GetString|GetInteger|GetLangSet)|WeightFromOpenType|Font(Sort|RenderPrepare|Match|SetDestroy)|LangSetHasLang|ConfigSubstitute|DefaultSubstitute|StrCmpIgnoreCase)' --allowlist-var 'FC_(SLANT_ITALIC|SLANT_ROMAN|MONO)' --raw-line '// SPDX-FileCopyrightText: 2001 Keith Packard' --raw-line '// SPDX-License-Identifier: LicenseRef-Fontconfig-Header' --raw-line '// Generated from fontconfig.h; full permission notice in native/Fontconfig-LICENSE.' --dynamic-loading Fc --dynamic-link-require-all --wrap-unsafe-ops --no-doc-comments --rust-edition 2021 --output ../src/fontconfig.rs

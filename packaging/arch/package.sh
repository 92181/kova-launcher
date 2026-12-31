#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "${ROOT}/packaging/arch"

if ! command -v makepkg >/dev/null 2>&1; then
  echo "makepkg is required to build the Arch package" >&2
  exit 1
fi

makepkg -sf
mkdir -p "${ROOT}/dist"
find "${ROOT}/packaging/arch" -maxdepth 1 -name '*.pkg.tar*' -exec cp -f {} "${ROOT}/dist/" \;

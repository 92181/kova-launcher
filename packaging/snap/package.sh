#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "${ROOT}/packaging/snap"

if ! command -v snapcraft >/dev/null 2>&1; then
  echo "snapcraft is required to build the Snap package" >&2
  exit 1
fi

snapcraft pack
mkdir -p "${ROOT}/dist"
find "${ROOT}/packaging/snap" -maxdepth 1 -name '*.snap' -exec cp -f {} "${ROOT}/dist/" \;

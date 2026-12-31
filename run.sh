#!/usr/bin/env bash
set -euo pipefail

RELEASE=false
PACKAGE=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --release)
      RELEASE=true
      shift
      ;;
    --package)
      PACKAGE=true
      shift
      ;;
    --)
      shift
      break
      ;;
    *)
      break
      ;;
  esac
done

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [[ "$PACKAGE" == true ]]; then
  "${ROOT}/packaging/arch/package.sh"
  "${ROOT}/packaging/appimage/package.sh"
  "${ROOT}/packaging/windows/package.sh"
  exit 0
fi

CARGO_ARGS=()
if [[ "$RELEASE" == true ]]; then
	echo "⚡⚡ RELEASE MODE ⚡⚡"
  CARGO_ARGS+=(--release)
fi

cargo run "${CARGO_ARGS[@]}" -p launcher-ui -- "$@"

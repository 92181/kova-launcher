#!/usr/bin/env bash
set -euo pipefail

RELEASE=false
PACKAGE_TARGET=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --release)
      RELEASE=true
      shift
      ;;
    --package)
      shift
      if [[ $# -gt 0 && "$1" != --* ]]; then
        PACKAGE_TARGET="$1"
        shift
      else
        PACKAGE_TARGET="auto"
      fi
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

if [[ -n "$PACKAGE_TARGET" ]]; then
  if [[ "$PACKAGE_TARGET" == "auto" ]]; then
    case "$(uname -s)" in
      MINGW*|MSYS*|CYGWIN*)
        PACKAGE_TARGET="windows"
        ;;
      *)
        if [[ -f /etc/arch-release ]] || command -v pacman >/dev/null 2>&1; then
          PACKAGE_TARGET="arch"
        elif command -v snapcraft >/dev/null 2>&1; then
          PACKAGE_TARGET="snap"
        else
          PACKAGE_TARGET="arch"
        fi
        ;;
    esac
  fi

  case "$PACKAGE_TARGET" in
    arch)
      "${ROOT}/packaging/arch/package.sh"
      ;;
    snap)
      "${ROOT}/packaging/snap/package.sh"
      ;;
    windows)
      "${ROOT}/packaging/windows/package.sh"
      ;;
    *)
      echo "Unknown package target: ${PACKAGE_TARGET} (expected arch, snap, or windows)" >&2
      exit 1
      ;;
  esac
  exit 0
fi

CARGO_ARGS=()
if [[ "$RELEASE" == true ]]; then
	echo "⚡⚡ RELEASE MODE ⚡⚡"
  CARGO_ARGS+=(--release)
fi

cargo run "${CARGO_ARGS[@]}" -p launcher-ui -- "$@"

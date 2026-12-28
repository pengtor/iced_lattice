#!/usr/bin/env bash

set -euo pipefail

SELF="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
cd "$(dirname "$SELF")/.."

MANIFEST=flatpak/io.github.pengtor.Lattice.Devel.json
if [ "${1:-}" = "--release" ]; then
    MANIFEST=flatpak/io.github.pengtor.Lattice.json
    shift
fi

missing=()
for tool in flatpak flatpak-builder appstreamcli; do
    command -v "$tool" >/dev/null 2>&1 || missing+=("$tool")
done

if [ ${#missing[@]} -gt 0 ]; then
    if command -v nix-shell >/dev/null 2>&1 && [ -z "${LATTICE_FLATPAK_SHELL:-}" ]; then
        echo "==> missing: ${missing[*]}; re-running inside nix-shell" >&2
        cmd=$(printf '%q ' "$SELF" "$@")
        exec env LATTICE_FLATPAK_SHELL=1 LATTICE_MANIFEST="$MANIFEST" \
            nix-shell -p flatpak flatpak-builder appstream --run "$cmd"
    fi
    echo "Missing required tools: ${missing[*]}" >&2
    echo "Install them, or run this script from a shell that provides them." >&2
    exit 1
fi

MANIFEST=${LATTICE_MANIFEST:-$MANIFEST}

theme_index="${XDG_DATA_HOME:-$HOME/.local/share}/flatpak/exports/share/icons/hicolor/index.theme"
if [ -e "$theme_index" ] && [ ! -w "$theme_index" ]; then
    chmod u+w "$theme_index" 2>/dev/null || true
fi

exec flatpak-builder \
    --user \
    --install \
    --force-clean \
    --install-deps-from=flathub \
    flatpak/build-dir \
    "$MANIFEST" \
    "$@"

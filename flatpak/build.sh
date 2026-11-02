#!/usr/bin/env bash
# Build Lattice as a Flatpak and install it for the current user.
#
# Usage:
#   ./flatpak/build.sh              # build the working tree (devel manifest)
#   ./flatpak/build.sh --release    # build the pinned release manifest
#
# Any other arguments are passed through to flatpak-builder.
#
# Building requires flatpak, flatpak-builder and appstreamcli (flatpak-builder
# runs `appstreamcli compose` when exporting). If any of them is missing and
# nix-shell is available, the script re-executes itself inside a nix-shell that
# provides them, so it works on a stock NixOS host.
#
# The first build also needs the freedesktop SDK and the Rust SDK extension;
# --install-deps-from=flathub fetches them, so a Flathub remote must exist:
#   flatpak remote-add --if-not-exists --user flathub \
#     https://dl.flathub.org/repo/flathub.flatpakrepo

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
        # Rebuild MANIFEST selection: --release was consumed above, so pass the
        # resolved manifest through the environment instead.
        exec env LATTICE_FLATPAK_SHELL=1 LATTICE_MANIFEST="$MANIFEST" \
            nix-shell -p flatpak flatpak-builder appstream --run "$cmd"
    fi
    echo "Missing required tools: ${missing[*]}" >&2
    echo "Install them, or run this script from a shell that provides them." >&2
    exit 1
fi

MANIFEST=${LATTICE_MANIFEST:-$MANIFEST}

# flatpak-builder writes the icon theme index into the export directory
# read-only, then fails to overwrite it on the next --install
# ("cp: cannot create regular file .../index.theme: Permission denied").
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

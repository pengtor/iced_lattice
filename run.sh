#!/usr/bin/env bash

set -euo pipefail
shopt -s nocaseglob
cd "$(dirname "$0")"

PROFILE=release
for arg in "$@"; do
    [ "$arg" = "--debug" ] && PROFILE=debug
done

glob_libdirs() {
    local out=""
    for pattern in "$@"; do
        for dir in /nix/store/${pattern}/lib /nix/store/${pattern}/lib64; do
            [ -d "$dir" ] && out="${out:+$out:}$dir"
        done
    done
    printf '%s' "$out"
}

NIX_LIBS="$(glob_libdirs \
    '*-libX11-*' '*-libXcursor-*' '*-libXrandr-*' '*-libXi-*' '*-libXext-*' \
    '*-libXrender-*' '*-libXinerama-*' '*-libXau-*' '*-libXdmcp-*' \
    '*-libXfixes-*' '*-libxcb-*' '*-xcb-util*' '*-libxkbcommon-*' \
    '*-vulkan-loader-*' '*-mesa-2*')"

export LD_LIBRARY_PATH="${NIX_LIBS}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

ICD="$(ls -d /nix/store/*-mesa-2*/share/vulkan/icd.d/lvp_icd.x86_64.json 2>/dev/null | head -1 || true)"
[ -n "$ICD" ] && export VK_ICD_FILENAMES="$ICD" VK_DRIVER_FILES="$ICD"
DRI="$(ls -d /nix/store/*-mesa-2*/lib/dri 2>/dev/null | head -1 || true)"
[ -n "$DRI" ] && export LIBGL_DRIVERS_PATH="$DRI"

if [ "$PROFILE" = release ]; then
    exec cargo run --release -p app "$@"
else
    exec cargo run -p app "$@"
fi

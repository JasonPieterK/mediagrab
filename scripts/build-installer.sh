#!/usr/bin/env bash
# Build dist/MediaGrab-Setup.exe on Linux. Needs: rust (target x86_64-pc-windows-gnu), mingw-w64, curl, unzip, nsis.
set -euo pipefail

YTDLP_URL="https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
YTDLP_SUMS_URL="https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS"
# LGPL build only. Check configure flags: no --enable-gpl, no --enable-nonfree. See docs/specs/decisions.md D4.
FFMPEG_URL="https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-n7.1-latest-win64-lgpl-7.1.zip"
FFMPEG_SUMS_URL="https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/checksums.sha256"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
BIN=dist/bin
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
mkdir -p "$BIN"

verify() { # file sums_url name
  if curl -fsSL "$2" -o "$TMP/sums" 2>/dev/null; then
    local want; want="$(grep -F "$3" "$TMP/sums" | awk '{print $1}' | head -n1)"
    [ -n "$want" ] || { echo "No checksum entry for $3" >&2; exit 1; }
    echo "$want  $1" | sha256sum -c - || { echo "Checksum failed for $3" >&2; exit 1; }
  else
    echo "Warning: no checksum file for $3. Not verified." >&2
  fi
}

echo "Build release exe"
cargo build --release --target x86_64-pc-windows-gnu -p mediagrab -p mediagrab-setup
mkdir -p target/release
cp target/x86_64-pc-windows-gnu/release/mediagrab.exe target/release/mediagrab.exe

if [ ! -f "$BIN/yt-dlp.exe" ]; then
  echo "Download yt-dlp: $YTDLP_URL"
  curl -fL "$YTDLP_URL" -o "$TMP/yt-dlp.exe"
  verify "$TMP/yt-dlp.exe" "$YTDLP_SUMS_URL" "yt-dlp.exe"
  cp "$TMP/yt-dlp.exe" "$BIN/yt-dlp.exe"
fi

if [ ! -f "$BIN/ffmpeg.exe" ]; then
  echo "Download ffmpeg: $FFMPEG_URL"
  curl -fL "$FFMPEG_URL" -o "$TMP/ffmpeg.zip"
  verify "$TMP/ffmpeg.zip" "$FFMPEG_SUMS_URL" "$(basename "$FFMPEG_URL")"
  unzip -j -o "$TMP/ffmpeg.zip" '*/bin/ffmpeg.exe' -d "$BIN"
fi

echo "Build installer"
VERSION="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -n1)"
makensis "-DVERSION=$VERSION" installer/mediagrab.nsi
cp target/x86_64-pc-windows-gnu/release/MediaGrab-Online-Setup.exe dist/MediaGrab-Online-Setup.exe
echo "Done: dist/MediaGrab-Setup.exe, dist/MediaGrab-Online-Setup.exe"

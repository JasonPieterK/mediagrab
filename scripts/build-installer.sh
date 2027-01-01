#!/usr/bin/env bash
# Build dist/MediaGrab-Setup.exe on Linux. Needs: rust (target x86_64-pc-windows-gnu), mingw-w64, curl, unzip, nsis.
set -euo pipefail

YTDLP_URL="https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download/yt-dlp.exe"
YTDLP_SUMS_URL="https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download/SHA2-256SUMS"
# LGPL build only. Check configure flags: no --enable-gpl, no --enable-nonfree. See docs/specs/decisions.md D4.
# Pinned to one month-end release (BtbN deletes the daily ones after about two weeks). To update: pick a newer autobuild-* tag and its win64-lgpl asset name.
FFMPEG_TAG="autobuild-2026-11-30-12-45"
FFMPEG_URL="https://github.com/BtbN/FFmpeg-Builds/releases/download/$FFMPEG_TAG/ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-8.1.zip"
FFMPEG_SUMS_URL="https://github.com/BtbN/FFmpeg-Builds/releases/download/$FFMPEG_TAG/checksums.sha256"
FFMPEG_PIN="$FFMPEG_TAG $(basename "$FFMPEG_URL")"

# yt-dlp needs a JavaScript runtime for YouTube. Pinned version: change DENO_VERSION to update.
DENO_VERSION="2.9.10"
DENO_URL="https://github.com/denoland/deno/releases/download/v$DENO_VERSION/deno-x86_64-pc-windows-msvc.zip"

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
    echo "Cannot fetch checksum file for $3" >&2; exit 1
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

if [ ! -f "$BIN/ffmpeg.exe" ] || [ "$(cat "$BIN/ffmpeg.version" 2>/dev/null)" != "$FFMPEG_PIN" ]; then
  echo "Download ffmpeg: $FFMPEG_URL"
  curl -fL "$FFMPEG_URL" -o "$TMP/ffmpeg.zip"
  verify "$TMP/ffmpeg.zip" "$FFMPEG_SUMS_URL" "$(basename "$FFMPEG_URL")"
  unzip -j -o "$TMP/ffmpeg.zip" '*/bin/ffmpeg.exe' -d "$BIN"
  echo "$FFMPEG_PIN" > "$BIN/ffmpeg.version"
fi

if [ ! -f "$BIN/deno.exe" ] || [ "$(cat "$BIN/deno.version" 2>/dev/null)" != "$DENO_VERSION" ]; then
  echo "Download deno: $DENO_URL"
  curl -fL "$DENO_URL" -o "$TMP/deno.zip"
  # The Windows checksum file is not always "hash  name", so take the first 64 hex digits.
  want="$(curl -fsSL "$DENO_URL.sha256sum" | grep -oiE '[0-9a-f]{64}' | head -n1 | tr A-F a-f)"
  [ -n "$want" ] && echo "$want  $TMP/deno.zip" | sha256sum -c - || { echo "Checksum failed for deno" >&2; exit 1; }
  unzip -o "$TMP/deno.zip" deno.exe -d "$BIN"
  echo "$DENO_VERSION" > "$BIN/deno.version"
fi

echo "Build installer"
VERSION="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -n1)"
makensis "-DVERSION=$VERSION" installer/mediagrab.nsi
cp target/x86_64-pc-windows-gnu/release/MediaGrab-Online-Setup.exe dist/MediaGrab-Online-Setup.exe
echo "Done: dist/MediaGrab-Setup.exe, dist/MediaGrab-Online-Setup.exe"

<p align="center">
  <img src="assets/icon.png" width="96" alt="MediaGrab logo">
</p>

<h1 align="center">MediaGrab</h1>

<p align="center">
  Download audio and video from web links on Windows. Fast, private, no Python.
</p>

<p align="center">
  🌐 <a href="https://jasonpieterk.github.io/mediagrab/">Website</a> · <a href="https://github.com/JasonPieterK/mediagrab/releases/latest/download/MediaGrab-Setup.exe">Download</a>
</p>

<p align="center">
  <a href="https://github.com/JasonPieterK/mediagrab/releases/latest"><img alt="Release" src="https://shieldcn.dev/github/release/JasonPieterK/mediagrab.svg"></a>
  <img alt="Platform" src="https://shieldcn.dev/badge/platform-Windows%2010%2F11-2563eb.svg">
  <img src="https://shieldcn.dev/github/stars/JasonPieterK/mediagrab.svg" alt="GitHub stars">
  <img alt="Built with Rust" src="https://shieldcn.dev/badge/built%20with-Rust-d97706.svg">
  <a href="LICENSE"><img alt="License: MIT" src="https://shieldcn.dev/badge/license-MIT-7c3aed.svg"></a>
</p>

<p align="center">
  <img src="assets/screenshots/download-dark.png" width="720" alt="MediaGrab download screen, dark theme">
</p>

> ⚠️ Download only content that you have the right to download.

## ⬇️ Install

1. Get [`MediaGrab-Setup.exe`](https://github.com/JasonPieterK/mediagrab/releases/latest/download/MediaGrab-Setup.exe), the full installer. A small `MediaGrab-Online-Setup.exe` is also on the [latest release](https://github.com/JasonPieterK/mediagrab/releases/latest).
2. Run it. No admin rights are needed.
3. Start MediaGrab from the Start menu or the desktop.

The installer includes **yt-dlp** and **ffmpeg**. The installer is not code signed yet, so Windows SmartScreen can show a warning.

## ✨ Features

| | |
|---|---|
| 🎵 **Formats** | MP3, MP4, FLAC, M4A, WAV, OPUS, GIF clip |
| 🔗 **Many ways to add** | Paste links, drop a `.txt` list, or search by name. Results show as cards with thumbnail, uploader and views, in pages (Previous / Next or arrow keys) |
| 📋 **Clipboard watch** | Copied links join the queue by themselves |
| 📑 **Playlists** | Pick items before the download starts |
| ✂️ **Power tools** | Trim, parallel downloads, speed limit, SponsorBlock, chapter split, audio normalize |
| 🏷️ **Clean files** | Embed thumbnail, metadata and subtitles. Clean titles. Nine naming modes. Sort into folders |
| 🔖 **Presets and channels** | Save your settings. Watch channels for new uploads |
| 🎤 **Lyrics** | Synced `.lrc` files from lrclib.net |
| 📱 **Phone share** | Send a file to your phone with a QR code |
| 🔔 **When done** | Toast, chime, or shutdown at the end of the queue |
| 🌗 **Themes** | Dark, Light, Mocha, Ocean and Matcha. The window icon follows the theme |
| ⏯️ **Control** | Pause, resume and cancel. Update yt-dlp from inside the app. Right-click menu on text inputs. Browse button for the output folder |
| 🔄 **Updates** | Auto-update with checksum check. Release notes show once after an update |
| 📊 **History** | Every download stays in history (no limit), stats, and CSV export |

## 🖼️ Screenshots

Screenshots show sample data.

<p align="center">
  <img src="assets/screenshots/queue-dark.png" width="48%" alt="Queue screen">
  <img src="assets/screenshots/options-dark.png" width="48%" alt="Options screen">
</p>
<p align="center">
  <img src="assets/screenshots/history-dark.png" width="48%" alt="History screen, dark theme">
  <img src="assets/screenshots/history-light.png" width="48%" alt="History screen, light theme">
</p>

## 🗂️ Your data

Settings and history are in `%APPDATA%\yt_grab\data.json`. The uninstaller keeps this folder unless you tick the box.

## 🛠️ Build from source

You need Rust (stable, MSVC target), the Visual Studio C++ Build Tools, and [NSIS](https://nsis.sourceforge.io/) (`makensis` on PATH).

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1
```

The script builds the app, downloads yt-dlp and an LGPL ffmpeg build, checks their SHA-256 sums, and writes `dist\MediaGrab-Setup.exe`.

To build the program only:

```powershell
cargo build --release -p mediagrab
```

To run the tests:

```powershell
cargo test --workspace
```

On Linux, `scripts/build-installer.sh` cross builds the installer (it needs the Windows GNU target).

## 📁 Project layout

| Folder | Content |
|---|---|
| `crates/core` | Download engine, yt-dlp commands, history store, phone share |
| `crates/app` | The Slint user interface and app glue |
| `installer` | NSIS script and license texts |
| `scripts` | Build scripts |
| `assets` | Icons, logo, screenshots |
| `docs` | Specs, design notes, license notes. See [docs/README.md](docs/README.md) |

## 📜 License

MediaGrab is released under the [MIT License](LICENSE). Copyright (c) 2026 Jason Pieter Kusumajaya.

## 🙏 Credits

MediaGrab stands on the work of others:

- [yt-dlp](https://github.com/yt-dlp/yt-dlp) does the downloading (Unlicense).
- [FFmpeg](https://ffmpeg.org/) converts media. The installer ships an LGPL build from [BtbN FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds).
- [Slint](https://slint.dev/) draws the interface.
- [Phosphor Icons](https://phosphoricons.com/) (MIT) are the icons.
- [lrclib.net](https://lrclib.net/) provides synced lyrics.
- [SponsorBlock](https://sponsor.ajay.app/) segment data comes through yt-dlp.

Full list with licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). License notes and open items: [docs/legal/licenses.md](docs/legal/licenses.md).

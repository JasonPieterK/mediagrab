# MediaGrab

MediaGrab is a Windows program. It downloads audio and video from web links. It uses yt-dlp. You do not need Python.

Download only content that you have the right to download.

## Install

1. Run `MediaGrab-Setup.exe`.
2. Do the steps in the installer. No admin rights are needed.
3. Start MediaGrab from the Start menu or the desktop.

The installer includes yt-dlp and ffmpeg.

## Features

- Formats: MP3, MP4, FLAC, M4A, WAV, OPUS, GIF clip.
- Paste links, drop a .txt file of links, or type a song name to search.
- Clipboard watch: copied links join the queue.
- Playlists: pick items before the download.
- Trim, parallel downloads, speed limit, SponsorBlock, chapter split, audio normalize.
- Embed thumbnail, metadata, and subtitles. Clean titles. Cookies from a browser.
- Nine naming modes. Sort into folders by channel or format.
- Presets and channel watch.
- Synced lyrics (.lrc) from lrclib.net.
- History, CSV export, stats, badges, and a tip of the day.
- Phone share with a QR code.
- Toast, chime, and shutdown when the queue is done.
- Dark and light theme. Update yt-dlp from inside the app. Pause, resume, and cancel.

## Build from source

Windows:

```
powershell -File scripts\build-installer.ps1
```

Linux (cross build):

```
scripts/build-installer.sh
```

You need Rust, NSIS (`makensis`), and the Windows GNU target for the Linux build. The script puts the result in `dist/MediaGrab-Setup.exe`.

To build the program only: `cargo build --release -p mediagrab`.

## Data

Settings and history are in `%APPDATA%\yt_grab\data.json`. The uninstaller keeps this folder unless you tick the box.

## Legacy version

The old Python version is still in the repository root (`yt_grab.py`, `engine.py`, `ui.py`, `store.py`, `extras.py`). It is the legacy version. The new app reads the same data file.

## Licenses

See `docs/licenses.md`.

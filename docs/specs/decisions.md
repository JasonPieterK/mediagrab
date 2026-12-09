# Decisions

Each decision has a reason. Change a decision here before you change the code.

## D1: GUI = Slint

- Slint is a Rust GUI toolkit. It makes native .exe files. It does not need a web view.
- Slint has a styling model that fits the Notion look.
- Rendering uses a software or Skia backend. No browser runtime is needed.

Risk: Slint licensing. Check before you ship.

- Slint offers GPLv3 and a royalty-free desktop license.
- GPLv3 forces the whole app to be GPL. Do not pick this route unless you accept that.
- The royalty-free desktop license has conditions. Read the current text. One known condition is an attribution element in the app UI.
- Decide the license before the first release.

## D2: Installer = NSIS

- NSIS (Nullsoft Scriptable Install System) builds a single setup .exe.
- Per-user install. No admin rights needed.
- Start menu and desktop shortcuts. Uninstaller.
- Script location (planned): `installer/mediagrab.nsi`.

## D3: Icons = Phosphor Icons (MIT)

- Phosphor Icons is an open icon set under the MIT license.
- The app uses Phosphor icons in many places: buttons, chips, cards, toasts, and tabs.
- Icons are SVG files in `assets/icons/`.
- The list of needed names is in `assets/icons/README.md`.
- Keep the MIT license notice in the repository. Add it when the icons are downloaded.
- Use one weight (Regular) for all icons. This keeps the look consistent.

## D4: Bundle yt-dlp and ffmpeg (LGPL build)

- The installer ships yt-dlp and ffmpeg. The user does not set up PATH.
- The app looks for the bundled files first. It uses PATH only as a fallback.
- The in-app "Update yt-dlp" button stays.

### yt-dlp license

- yt-dlp uses The Unlicense (public domain dedication).
- No obligation applies to the installer beyond keeping the license text.

### ffmpeg license

- ffmpeg is LGPL 2.1 or later by default.
- Some builds are GPL. A GPL build turns the whole app into GPL-licensed code when linked. ffmpeg runs as a separate process here, so the risk is lower. Still, pick the LGPL build.
- Use an "LGPL" or "essentials" build only after you read its configure flags. Some builds named "essentials" are GPL. Check for `--enable-gpl` and `--enable-nonfree`. Do not use a build with either flag.
- Ship the ffmpeg license text and the source offer with the installer.
- Name the exact build and version in the README when it is set.

Risk: wrong build choice. This can make the installer GPL or non-free. Check the flags each release.

## D5: Data = same `%APPDATA%\yt_grab\data.json`

- The new app reads and writes the same file as the Python app.
- Users keep their history, stats, badges, and presets.
- No migration step is needed.
- Use serde with the same keys and defaults. See `docs/specs/context.md`.
- Unknown keys in the file are kept on save.

## D6: Core logic in `crates/core` (tests on Linux)

- All logic lives in `crates/core`. This crate has no GUI code.
- Windows-only calls are behind `cfg(windows)`. On Linux, these calls are stubs.
- Unit tests run on Linux with `cargo test -p mediagrab-core`.
- The app crate (`crates/app`) holds the Slint UI and the glue code only.

## D7: Async = std threads and channels

- No async runtime.
- Each job runs one subprocess with one reader thread. This is the same model as the Python app.

## D8: Other choices

| Topic | Choice |
|---|---|
| Pause | Suspend the process with `NtSuspendProcess` (through `windows-sys`) |
| Toast | `windows` crate or `winrt-notification` |
| Chime | `Beep` or `PlaySound` through `windows-sys` |
| HTTP (lyrics, thumbnails, share) | `ureq` |
| QR code | `qrcode` crate, drawn as a bitmap |
| Terminal-only features | Removed. Tips and badges become UI cards. |
| Platform | Windows only |

## Open items

- License choice for the app (Slint terms).
- Exact ffmpeg build and version.
- Publisher name (`REPLACE_ME_PUBLISHER_NAME`).
- App GUID for the NSIS uninstall key (`REPLACE_ME_APP_ID_GUID`).
- Code signing (`REPLACE_ME_CODESIGN_CERT`). Out of scope for now.

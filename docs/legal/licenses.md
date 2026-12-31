# Licenses

| Part | License | Note |
|---|---|---|
| MediaGrab (this app) | MIT | See `LICENSE` in the repo root. |
| Slint (GUI toolkit) | GPLv3, or the royalty-free desktop terms | Open item. See below. |
| ffmpeg | LGPL 3 or later (BtbN build n8.1, built with `--enable-version3`) | Use an LGPL build only. No `--enable-gpl`. No `--enable-nonfree`. |
| yt-dlp | The Unlicense | Keep the license text. |
| Phosphor Icons | MIT | Notice is in `assets/icons/LICENSE-phosphor.txt`. |

## Open decision: Slint license

The app license is MIT. The Slint license choice stays open.
Slint offers GPLv3 or royalty-free desktop terms. An MIT app needs the royalty-free terms. Read the current Slint terms and add the required attribution before release.

- GPLv3: the whole app must be GPLv3.
- Royalty-free desktop terms: read the current text. One known condition is an attribution element in the app UI.

## ffmpeg

- ffmpeg runs as a separate process.
- Ship the license text and the source offer with the installer.
- The source offer in `combined.txt` names the exact build: BtbN FFmpeg-Builds, FFmpeg n8.1.3-1018-g945159fc5b, built 2026-11-30. Update it when the bundled build changes.
- Check the configure flags for each release.

## Installer files

`installer/licenses/` holds the texts that the installer shows.
The license page shows the MIT text first, then the FFmpeg source offer, the LGPL 3 text, and the GPL 3 text, then the yt-dlp Unlicense text, then the Deno MIT text. This is `combined.txt`.
The installer also copies `MIT.txt`, `THIRD_PARTY_NOTICES.txt`, `ffmpeg-LGPL-3.0.txt`, `ffmpeg-GPL-3.0.txt`, `yt-dlp-Unlicense.txt`, and `deno-MIT.txt` to `licenses\` in the install folder.
The root files `LICENSE` and `THIRD_PARTY_NOTICES.md` are the sources for these copies. Update both when one changes.
The full LGPL 3 and GPL 3 texts ship. LGPL 3 incorporates GPL 3.

## Code signing

See [code-signing.md](code-signing.md).

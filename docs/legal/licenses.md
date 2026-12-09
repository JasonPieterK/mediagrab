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
- Name the exact build and version in the README when it is set. This is an open item.
- Check the configure flags for each release.

## Installer files

`installer/licenses/` holds the texts that the installer shows.
The license page shows the MIT text first, then the FFmpeg LGPL text, then the yt-dlp Unlicense text. This is `combined.txt`.
The installer also copies `MIT.txt` and `THIRD_PARTY_NOTICES.txt` to `licenses\` in the install folder.
The root files `LICENSE` and `THIRD_PARTY_NOTICES.md` are the sources for these copies. Update both when one changes.
Replace the ffmpeg file with the full LGPL text before release.

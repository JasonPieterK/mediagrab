# Licenses

| Part | License | Note |
|---|---|---|
| Slint (GUI toolkit) | GPLv3, or the royalty-free desktop terms | Open decision. See below. |
| ffmpeg | LGPL 2.1 or later | Use an LGPL build only. No `--enable-gpl`. No `--enable-nonfree`. |
| yt-dlp | The Unlicense | Keep the license text. |
| Phosphor Icons | MIT | Notice is in `assets/icons/LICENSE-phosphor.txt`. |

## Open decision: Slint license

The app license is not chosen yet. Choose one before the first release.

- GPLv3: the whole app must be GPLv3.
- Royalty-free desktop terms: read the current text. One known condition is an attribution element in the app UI.

## ffmpeg

- ffmpeg runs as a separate process.
- Ship the license text and the source offer with the installer.
- Name the exact build and version in the README when it is set. This is an open item.
- Check the configure flags for each release.

## Installer files

`installer/licenses/` holds the texts that the installer shows. Replace the ffmpeg file with the full LGPL text before release.

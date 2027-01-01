# yt-dlp nightly

## Spec
- Stable yt-dlp fails the YouTube bot check. The nightly build passes it.
- The installer bundles the nightly `yt-dlp.exe`. It keeps the SHA-256 check.
- "Update yt-dlp" moves the installed copy to nightly. The winget fallback stays.
- A "not a bot" error shows: "YouTube blocked this. Update yt-dlp, then retry."

## Plan
1. Build scripts: download from `yt-dlp/yt-dlp-nightly-builds`.
2. `update_ytdlp`: run `--update-to nightly`. Read stderr to find a failure.
3. Queue rows and the read dialog: show the short message.
4. Release 0.8.13.

## Known limit
A local build reuses `dist\bin\yt-dlp.exe`. Delete that file to get nightly.

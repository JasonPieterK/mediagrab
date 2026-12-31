# Third-party notices

MediaGrab is MIT licensed. See `LICENSE`.
MediaGrab uses and ships the work of other people. This file credits them.

## Bundled programs and services

| Name | Used for | License | Link |
|---|---|---|---|
| yt-dlp | Downloads media. Bundled as `yt-dlp.exe`. | The Unlicense | https://github.com/yt-dlp/yt-dlp |
| Deno | Runs the YouTube JavaScript for yt-dlp. Bundled as `deno.exe`. | MIT | https://github.com/denoland/deno |
| FFmpeg | Converts and merges media. Bundled as `ffmpeg.exe` from the BtbN FFmpeg-Builds n8.1 release (FFmpeg n8.1.3-1018-g945159fc5b, built 2026-11-30). | LGPL 3 or later (the build uses `--enable-version3`) | https://ffmpeg.org/download.html and https://github.com/BtbN/FFmpeg-Builds |
| Slint | GUI toolkit. | See `docs/legal/licenses.md` | https://slint.dev |
| Phosphor Icons | Interface icons. | MIT (`assets/icons/LICENSE-phosphor.txt`) | https://phosphoricons.com |
| lrclib.net | Synced lyrics service. Used at runtime. | Service. See its site for terms. | https://lrclib.net |
| SponsorBlock | Sponsor segment data. Used through yt-dlp. | Service. See its site for terms. | https://sponsor.ajay.app |

FFmpeg runs as a separate program. The FFmpeg license is LGPL 3 or later.
You can get the FFmpeg source from the links above.
You can also ask the author for the exact source of the bundled build.

## Rust crates (direct dependencies)

| Crate | Used for | License | Link |
|---|---|---|---|
| slint | GUI toolkit | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | https://github.com/slint-ui/slint |
| slint-build | Compiles the UI files at build time | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | https://github.com/slint-ui/slint |
| arboard | Clipboard access | MIT OR Apache-2.0 | https://github.com/1Password/arboard |
| serde | Data structures to and from text | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_json | JSON files | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| ureq | HTTP requests | MIT OR Apache-2.0 | https://github.com/algesten/ureq |
| qrcode | QR codes for phone share | MIT OR Apache-2.0 | https://github.com/kennytm/qrcode-rust |
| getrandom | Random bytes | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| winresource | Windows exe resources at build time | MIT | https://github.com/BenjaminRI/winresource |

Licenses come from `cargo metadata`. Crates that these crates pull in have their own licenses.
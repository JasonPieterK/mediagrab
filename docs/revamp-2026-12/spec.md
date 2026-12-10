# MediaGrab ease-of-access revamp

## Context
MediaGrab = Rust + Slint 1.19 Windows app (`crates/app`, `crates/core`), NSIS installer, repo `JasonPieterK/mediagrab`. User reports: logo off-center, no right-click paste, search results too bare, output folder needs typed path, no app updater. Goal: fix all, plus extra accessibility wins.

## Docs (save to `docs/revamp-2026-12/` after approval)
- spec.md: items A-I below as requirements.
- decisions.md: no new heavy deps; reuse PowerShell dialog pattern; GitHub Releases as update source.

## Work items
A. **Icon centering** (easy)
- Measure glyph bbox in `assets/logo/app.svg`; shift to optical center (slightly up of geometric center).
- Mirror offsets in `scripts/make_icon.py` (hand-redraws SVG), regenerate `assets/icon.ico` + `icon.png`.

B. **Right-click menu on inputs** (medium)
- Slint 1.19 `ContextMenuArea` around URL input (`ui/home.slint`) and `Field` (`ui/components.slint`): Cut, Copy, Paste, Select all, Clear.
- Paste reuses `on_paste` (`main.rs:233`, arboard).

C. **Rich search results** (medium)
- `ytdlp.rs:139` print adds `%(uploader)s`, `%(view_count)s`, `%(upload_date)s`; extend `SearchRow` + `parse_search` (+ unit test).
- Count 5 -> 8. Thumbnails: `https://i.ytimg.com/vi/{id}/mqdefault.jpg` via existing `thumbnail_bytes` (`ytdlp.rs:201`), loaded on worker threads, fed to UI as `image`.
- New card row in `home.slint:67-77`: 120x68 thumb, title (2 lines), uploader, views, duration badge on thumb. Placeholder while loading.

D. **Folder picker** (easy)
- `system.rs`: `pick_folder()` copying `pick_txt` pattern with `FolderBrowserDialog`.
- `options.slint:89`: "Browse" button next to path field; keep text field editable.

E. **Auto-updater** (hard)
- Single version source: `crates/app/Cargo.toml` `version.workspace = true`; NSIS gets `/DVERSION` from build script.
- Show version in Options (`env!("CARGO_PKG_VERSION")`).
- On start (and "Check for updates" button): GET `api.github.com/repos/JasonPieterK/mediagrab/releases/latest`, semver-compare tag.
- If newer: banner "Update to vX.Y.Z" -> download `MediaGrab-Setup.exe` asset to temp, verify SHA256 from release `.sha256` asset, run installer `/S`, quit app.
- HTTP via `ureq` (small) unless PowerShell `Invoke-RestMethod` suffices; pick ureq for clean errors.
- GitHub Actions `release.yml`: on tag `v*`, run build-installer.ps1, upload exe + sha256. Unsigned unless `MEDIAGRAB_SIGN_THUMBPRINT` secret exists.
- Toggle "Check for updates on start" in Options.

## Proposed extras (included unless you strike them)
F. Keyboard: Enter = Add/Search, Esc closes results, arrow keys + Enter in results, Ctrl+V focuses input and pastes, Ctrl+, opens Options.
G. Tooltips on icon-only buttons (refresh, theme, open folder, browse).
H. Visible focus ring on `Button`, `IconButton`, `Chip`, result rows; `accessible-label`/`accessible-role` on all controls (screen readers).
I. After download: "Open file" / "Show in folder" actions on finished job; Windows toast optional (skip unless cheap).

## Risks
- `ContextMenuArea` API in 1.19 may differ; fallback = custom `PopupWindow`.
- Silent install over running exe: app must exit before installer copies; installer kills process if needed.
- GitHub API rate limit (60/h unauth) fine for startup check.
- Unsigned installer triggers SmartScreen on update.

## Out of scope
Code signing purchase, store publishing, landing site changes.

## Open placeholders
- Publisher name: set to "Jason Pieter Kusumajaya" (2026-12-10).

## Grouping (sub-agents, after approval)
| Group | Diff | Items | Model |
|---|---|---|---|
| 1 | easy | A, D, G | Haiku |
| 2 | medium | B, C, F, H, I (UI files shared) | Sonnet |
| 3 | hard | E | Sonnet |
Run 1+3 parallel, then 2 (shares options.slint with D/E: 2 runs last).

## Verification
- `cargo test -p core` (parse_search test), `cargo build --release`.
- Launch exe, screenshot: icon centered, right-click menu, search cards w/ thumbs, Browse picks folder.
- Updater: fake older version (0.0.1) build vs a test release; confirm banner, download, hash check, install.

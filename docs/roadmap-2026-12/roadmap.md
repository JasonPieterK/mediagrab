# Roadmap Dec 2026

This roadmap lists the planned releases. Each release has one focus area.
Releases run in the order shown. For the reasons, see [decisions.md](decisions.md).

## Releases

| Release | Items | Status |
|---|---|---|
| v0.2.3 | Update progress bar (glyph runner). Release notes dialog with New and Fixed groups. Bug fixes from the Dec 2026 review (see [decisions.md](decisions.md)). | Ready, not released |
| v0.3.0 UI shell | Drag and drop. Queue reorder and job detail panel. Ctrl+K command palette. Accent color and font size. Skeleton loading. Undo toast. Window state memory. Empty states. | Planned |
| v0.4.0 Windows | System tray with menu. Mini player window. | Planned |
| v0.5.0 Library | History search and filters. Duplicate guard. Metadata and cover editor. Auto-sort into folders. File name templates. | Planned |
| v0.6.0 Download engine | Subtitles and audio track. Scheduler. Playlist picker. Resume broken downloads. Per-channel presets. | Planned |
| v0.7.0 Fun | Confetti. Sound packs. Achievement toasts. Mascot status line. Daily tip. Snow and Sakura themes. | Planned |
| v0.8.0 Fun 2 | Wrapped yearly card. Random pick. Download race view. | Planned |
| Later | Thumbnails for all sites. Show a picture in the queue and history rows for sites other than YouTube. | Planned |
| Last (no version) | Spring animation pass over the whole UI. Overshoot curves and a few Rust spring timers. Shared Theme constants. A "Fun animations" switch. Reduce motion is respected. | Planned |

## Rules for every release

- Use one branch and one pull request (PR) for each release.
- Bump the version. Add a section to `CHANGELOG.md` with `### New` and `### Fixed` headings. Do this before you create the tag.
- Run the tests and the linter once. Do this before you open the PR.
- Check the release in a demo build. Set `MEDIAGRAB_DATA_DIR` to a demo folder. Never run the check against the real data folder.
- Commit only after the owner gives a yes.

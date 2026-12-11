# Decisions

- UI first, then library, engine, fun: the UI shell gives the base for the later features.
- Releases run in order: they share UI files, so parallel work would cause merge conflicts.
- Sonnet for medium and hard work, Haiku for easy work: Sonnet handles complex code. Haiku handles simple tasks at lower cost.
- Seasonal themes are color palettes only: palettes change the look with low risk. They do not change layout or behavior.
- Tray uses the tray-icon crate: Slint has no tray API.
- Spring look uses overshoot curves plus a few Rust spring timers: Slint has no spring easing.
- Local installer build is allowed when CI is slow: it avoids waiting on CI. The release assets must match the published SHA256 values.

## Fixes from the Dec 2026 bug review

These fixes go into v0.2.3.

- `data.json` atomic save: a save writes to a temporary file first. A crash cannot leave a partial file.
- PowerShell quote escaping: quotes in paths and arguments are escaped. Paths with quotes run correctly.
- Process-tree kill: stopping a job also stops its child processes.
- Search result tokens: search results use the correct tokens. Results match the query.
- Fail-closed checksums in build scripts: a build stops when a checksum does not match or is missing.
- Pinned CI actions: CI actions use fixed versions. An update to an action cannot change the build without review.

# Decisions: ease-of-access revamp (2026-12-10)

- Do not add heavy dependencies. Use `ureq` for HTTP in the updater only.
- Use the PowerShell WinForms dialog pattern (`pick_txt` in `crates/core/src/system.rs`) for the folder picker.
- Use GitHub Releases (`JasonPieterK/mediagrab`) as the update source. Verify the installer with a SHA256 asset before it runs.
- Use the YouTube thumbnail URL `https://i.ytimg.com/vi/{id}/mqdefault.jpg` for search thumbnails.
- Use one version source: `[workspace.package]` in `Cargo.toml`.

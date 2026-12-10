# Release checklist

1. Set `version` in `[workspace.package]` in `Cargo.toml`.
2. Apply `online-setup-links.patch`: `git apply docs/release/online-setup-links.patch`. The patch points the landing page and README downloads to `MediaGrab-Online-Setup.exe`. Do this only for the first release that has that file.
3. Commit, then push tag `vX.Y.Z`. CI builds and uploads `MediaGrab-Setup.exe`, `.sha256` and `MediaGrab-Online-Setup.exe`.

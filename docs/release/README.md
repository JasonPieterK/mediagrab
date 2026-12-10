# Release checklist

1. Set `version` in `[workspace.package]` in `Cargo.toml`.
2. Write the `CHANGELOG.md` section for the new version before you tag. Use a `## X.Y.Z` heading and `- ` bullet lines. The release job fails if the section is missing.
3. Apply `online-setup-links.patch`: `git apply docs/release/online-setup-links.patch`. The patch points the landing page and README downloads to `MediaGrab-Online-Setup.exe`. Do this only for the first release that has that file.
4. Commit, then push tag `vX.Y.Z`. CI builds and uploads `MediaGrab-Setup.exe`, `.sha256` and `MediaGrab-Online-Setup.exe`.

# Release checklist

1. Set `version` in `[workspace.package]` in `Cargo.toml`.
2. Write the `CHANGELOG.md` section for the new version before you tag. Use `- ` bullet lines. The release job fails if the section is missing or has no bullets. It checks this before the build.
   - Accepted headings: `## X.Y.Z`, `## X.Y.Z - YYYY-MM-DD` and `## [X.Y.Z] - YYYY-MM-DD`.
   - Optional subheadings in the section: `### New` and `### Fixed`. They go into the release notes as written.
3. Apply `online-setup-links.patch`: `git apply docs/release/online-setup-links.patch`. The patch points the landing page and README downloads to `MediaGrab-Online-Setup.exe`. Do this only for the first release that has that file.
4. Commit, then push tag `vX.Y.Z`. CI builds and uploads `MediaGrab-Setup.exe`, `.sha256` and `MediaGrab-Online-Setup.exe`.

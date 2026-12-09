# Code signing

## Why

Windows SmartScreen warns about unsigned installers. Users see "Windows protected your PC".
A signed installer shows the publisher name. The warning gets weaker as the file gains reputation.
Signing alone does not remove the warning at once. Reputation also grows with downloads.

## Options

Prices and eligibility change. Check the vendor page before you apply.

| Option | Cost | Notes |
|---|---|---|
| SignPath Foundation | Free for open source projects | Apply at signpath.org. An MIT repo qualifies. Signing runs in their CI, so you need a GitHub Actions workflow. |
| Azure Artifact Signing (formerly Trusted Signing) | Low monthly price | Check current eligibility for individuals. |
| Certum open source code signing certificate | Low yearly price | Needs a hardware token. |
| OV certificate from another CA | Yearly price | Builds SmartScreen reputation over time. |
| EV certificate from another CA | Higher yearly price | Gives instant SmartScreen reputation. |

## Recommendation

1. Try SignPath Foundation first. It is free and fits an MIT project.
2. If SignPath does not accept the project, use Azure Artifact Signing.

SignPath signs in its own CI. The local script below does not apply to it. Add a GitHub Actions workflow for that route.

## Use a certificate with the build script

This works for a certificate in the Windows certificate store (Certum, OV, EV, or an imported file).

1. Install the certificate in `Cert:\CurrentUser\My`. For a hardware token, install the vendor driver and plug in the token.
2. Find the SHA-1 thumbprint: `Get-ChildItem Cert:\CurrentUser\My`.
3. Set the variable: `$env:MEDIAGRAB_SIGN_THUMBPRINT = '<thumbprint>'`.
4. Run `scripts\build-installer.ps1`.

The script finds the newest `signtool.exe` in the Windows SDK. It fails with a clear message if the SDK is missing.
It signs `target\release\mediagrab.exe` before the installer build. It signs `dist\MediaGrab-Setup.exe` after the build. Then it runs `signtool verify /pa` on the installer.
Without the variable, the script prints `Not code signed (set MEDIAGRAB_SIGN_THUMBPRINT to sign).` and continues.

Never commit a certificate, a private key, or a password.

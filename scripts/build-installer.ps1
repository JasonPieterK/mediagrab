# Build dist\MediaGrab-Setup.exe on Windows. Needs: rust, NSIS (makensis on PATH).
$ErrorActionPreference = 'Stop'

$YtdlpUrl      = 'https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download/yt-dlp.exe'
$YtdlpSumsUrl  = 'https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download/SHA2-256SUMS'
# LGPL build only (LGPL 3 or later, built with --enable-version3). Check configure flags: no --enable-gpl, no --enable-nonfree. See docs/specs/decisions.md D4.
# Pinned to one month-end release (BtbN deletes the daily ones after about two weeks). To update: pick a newer autobuild-* tag and its win64-lgpl asset name.
$FfmpegTag     = 'autobuild-2026-11-30-12-45'
$FfmpegUrl     = "https://github.com/BtbN/FFmpeg-Builds/releases/download/$FfmpegTag/ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-8.1.zip"
$FfmpegSumsUrl = "https://github.com/BtbN/FFmpeg-Builds/releases/download/$FfmpegTag/checksums.sha256"
$FfmpegPin     = "$FfmpegTag " + (Split-Path $FfmpegUrl -Leaf)

# yt-dlp needs a JavaScript runtime for YouTube. Pinned version: change $DenoVersion to update.
$DenoVersion   = '2.9.10'
$DenoUrl       = "https://github.com/denoland/deno/releases/download/v$DenoVersion/deno-x86_64-pc-windows-msvc.zip"
$DenoSumsUrl   = "$DenoUrl.sha256sum"

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
$Bin = Join-Path $Root 'dist\bin'
$Tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
New-Item -ItemType Directory -Force $Bin, $Tmp | Out-Null

function Test-Sum($File, $SumsUrl, $Name) {
  # Content is byte[] when the server sends application/octet-stream. Decode it first.
  try {
    $raw = (Invoke-WebRequest $SumsUrl -UseBasicParsing).Content
    if ($raw -is [byte[]]) { $raw = [Text.Encoding]::UTF8.GetString($raw) }
    $sums = $raw -split "`n"
  }
  catch { throw "Cannot fetch checksum file for ${Name}: $_" }
  $line = $sums | Where-Object { $_ -like "*$Name*" } | Select-Object -First 1
  if (-not $line) { throw "No checksum entry for $Name" }
  $want = ($line -split '\s+')[0].ToLower()
  $got = (Get-FileHash $File -Algorithm SHA256).Hash.ToLower()
  if ($want -ne $got) { throw "Checksum failed for $Name" }
}
# Optional signing. Set MEDIAGRAB_SIGN_THUMBPRINT to the SHA-1 thumbprint of a cert in the user cert store.
$SignThumb = $env:MEDIAGRAB_SIGN_THUMBPRINT
function Find-SignTool {
  $st = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
  if (-not $st) { throw 'MEDIAGRAB_SIGN_THUMBPRINT is set but signtool.exe was not found. Install the Windows SDK.' }
  $st.FullName
}
function Sign-File($File) {
  & $script:SignTool sign /sha1 $SignThumb /fd sha256 /tr http://timestamp.digicert.com /td sha256 /d MediaGrab $File
  if ($LASTEXITCODE) { throw "signtool sign failed for $File" }
  & $script:SignTool verify /pa $File
  if ($LASTEXITCODE) { throw "signtool verify failed for $File" }
}
try {
  Write-Host 'Build release exe'
  cargo build --release -p mediagrab -p mediagrab-setup
  if ($LASTEXITCODE) { throw 'cargo build failed' }

  if ($SignThumb) {
    $script:SignTool = Find-SignTool
    Write-Host 'Sign mediagrab.exe'
    Sign-File (Join-Path $Root 'target\release\mediagrab.exe')
    Sign-File (Join-Path $Root 'target\release\MediaGrab-Online-Setup.exe')
  } else { Write-Host 'Not code signed (set MEDIAGRAB_SIGN_THUMBPRINT to sign).' }

  # yt-dlp has no pinned version: refresh the cached copy when it is older than 30 days.
  $Yt = "$Bin\yt-dlp.exe"
  if (-not (Test-Path $Yt) -or ((Get-Date) - (Get-Item $Yt).LastWriteTime).TotalDays -gt 30) {
    Remove-Item $Yt -Force -ErrorAction SilentlyContinue
    Write-Host "Download yt-dlp: $YtdlpUrl"
    Invoke-WebRequest $YtdlpUrl -OutFile "$Tmp\yt-dlp.exe" -UseBasicParsing
    Test-Sum "$Tmp\yt-dlp.exe" $YtdlpSumsUrl 'yt-dlp.exe'
    Copy-Item "$Tmp\yt-dlp.exe" "$Bin\yt-dlp.exe"
  }
  $VerFile = "$Bin\ffmpeg.version"
  if (-not (Test-Path "$Bin\ffmpeg.exe") -or -not (Test-Path $VerFile) -or ((Get-Content $VerFile -Raw).Trim() -ne $FfmpegPin)) {
    Write-Host "Download ffmpeg: $FfmpegUrl"
    Invoke-WebRequest $FfmpegUrl -OutFile "$Tmp\ffmpeg.zip" -UseBasicParsing
    Test-Sum "$Tmp\ffmpeg.zip" $FfmpegSumsUrl (Split-Path $FfmpegUrl -Leaf)
    Expand-Archive "$Tmp\ffmpeg.zip" "$Tmp\ff" -Force
    Copy-Item (Get-ChildItem "$Tmp\ff" -Recurse -Filter ffmpeg.exe | Select-Object -First 1).FullName "$Bin\ffmpeg.exe" -Force
    Set-Content $VerFile $FfmpegPin -Encoding ascii
  }

  $DenoVerFile = "$Bin\deno.version"
  if (-not (Test-Path "$Bin\deno.exe") -or -not (Test-Path $DenoVerFile) -or ((Get-Content $DenoVerFile -Raw).Trim() -ne $DenoVersion)) {
    Write-Host "Download deno: $DenoUrl"
    Invoke-WebRequest $DenoUrl -OutFile "$Tmp\deno.zip" -UseBasicParsing
    $raw = (Invoke-WebRequest $DenoSumsUrl -UseBasicParsing).Content
    if ($raw -is [byte[]]) { $raw = [Text.Encoding]::UTF8.GetString($raw) }
    $want = [regex]::Match($raw, '\b[0-9a-fA-F]{64}\b').Value
    if (-not $want -or $want -ne (Get-FileHash "$Tmp\deno.zip" -Algorithm SHA256).Hash) { throw 'Checksum failed for deno' }
    Expand-Archive "$Tmp\deno.zip" "$Tmp\deno" -Force
    Copy-Item "$Tmp\deno\deno.exe" "$Bin\deno.exe" -Force
    Set-Content $DenoVerFile $DenoVersion -Encoding ascii
  }

  Write-Host 'Build installer'
  $Version = (Select-String -Path (Join-Path $Root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
  makensis "/DVERSION=$Version" installer\mediagrab.nsi
  if ($LASTEXITCODE) { throw 'makensis failed' }
  makensis "/DVERSION=$Version" /DUPDATE installer\mediagrab.nsi
  if ($LASTEXITCODE) { throw 'makensis (update) failed' }
  if ($SignThumb) {
    Write-Host 'Sign installer'
    Sign-File (Join-Path $Root 'dist\MediaGrab-Setup.exe')
    Sign-File (Join-Path $Root 'dist\MediaGrab-App-Update.exe')
  }
  Copy-Item (Join-Path $Root 'target\release\MediaGrab-Online-Setup.exe') (Join-Path $Root 'dist\MediaGrab-Online-Setup.exe')
  Write-Host 'Done: dist\MediaGrab-Setup.exe, dist\MediaGrab-App-Update.exe, dist\MediaGrab-Online-Setup.exe'
} finally {
  Remove-Item $Tmp -Recurse -Force -ErrorAction SilentlyContinue
}

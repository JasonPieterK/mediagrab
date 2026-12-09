# Build dist\MediaGrab-Setup.exe on Windows. Needs: rust, NSIS (makensis on PATH).
$ErrorActionPreference = 'Stop'

$YtdlpUrl      = 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe'
$YtdlpSumsUrl  = 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS'
# LGPL build only. Check configure flags: no --enable-gpl, no --enable-nonfree. See docs/specs/decisions.md D4.
$FfmpegUrl     = 'https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-n8.1-latest-win64-lgpl-8.1.zip'
$FfmpegSumsUrl = 'https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/checksums.sha256'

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
  catch { Write-Warning "No checksum file for $Name. Not verified."; return }
  $line = $sums | Where-Object { $_ -like "*$Name*" } | Select-Object -First 1
  if (-not $line) { throw "No checksum entry for $Name" }
  $want = ($line -split '\s+')[0].ToLower()
  $got = (Get-FileHash $File -Algorithm SHA256).Hash.ToLower()
  if ($want -ne $got) { throw "Checksum failed for $Name" }
}

try {
  Write-Host 'Build release exe'
  cargo build --release -p mediagrab
  if ($LASTEXITCODE) { throw 'cargo build failed' }

  if (-not (Test-Path "$Bin\yt-dlp.exe")) {
    Write-Host "Download yt-dlp: $YtdlpUrl"
    Invoke-WebRequest $YtdlpUrl -OutFile "$Tmp\yt-dlp.exe" -UseBasicParsing
    Test-Sum "$Tmp\yt-dlp.exe" $YtdlpSumsUrl 'yt-dlp.exe'
    Copy-Item "$Tmp\yt-dlp.exe" "$Bin\yt-dlp.exe"
  }
  if (-not (Test-Path "$Bin\ffmpeg.exe")) {
    Write-Host "Download ffmpeg: $FfmpegUrl"
    Invoke-WebRequest $FfmpegUrl -OutFile "$Tmp\ffmpeg.zip" -UseBasicParsing
    Test-Sum "$Tmp\ffmpeg.zip" $FfmpegSumsUrl (Split-Path $FfmpegUrl -Leaf)
    Expand-Archive "$Tmp\ffmpeg.zip" "$Tmp\ff" -Force
    Copy-Item (Get-ChildItem "$Tmp\ff" -Recurse -Filter ffmpeg.exe | Select-Object -First 1).FullName "$Bin\ffmpeg.exe"
  }

  Write-Host 'Build installer'
  makensis installer\mediagrab.nsi
  if ($LASTEXITCODE) { throw 'makensis failed' }
  Write-Host 'Done: dist\MediaGrab-Setup.exe'
} finally {
  Remove-Item $Tmp -Recurse -Force -ErrorAction SilentlyContinue
}

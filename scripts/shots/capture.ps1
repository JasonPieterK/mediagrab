# Capture site screenshots from demo data. Never points the app at the real data folder.
param(
    [string]$Exe = "target\release\mediagrab.exe",
    [string]$Out = "site\assets",
    # Capture only the download screen in this theme (dark, light, mocha, ocean, matcha).
    [string]$Theme
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT { public int Left, Top, Right, Bottom; }
public static class W {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint f);
    [DllImport("user32.dll")] public static extern bool AdjustWindowRectEx(ref RECT r, uint style, bool menu, uint exStyle);
    [DllImport("user32.dll")] public static extern uint GetWindowLong(IntPtr h, int i);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
}
"@
[W]::SetProcessDPIAware() | Out-Null

$root = Split-Path (Split-Path $PSScriptRoot)
$exePath = if ([IO.Path]::IsPathRooted($Exe)) { $Exe } else { (Resolve-Path (Join-Path $root $Exe)).Path }
$outDir = if ([IO.Path]::IsPathRooted($Out)) { $Out } else { Join-Path $root $Out }
New-Item -ItemType Directory -Force $outDir | Out-Null
$demo = Join-Path $PSScriptRoot "demo-data.json"
# 1.3x of the 1086x753 layout: the largest size that fits a 1080p screen. Off-screen parts are never drawn.
$Scale = "1.3"; $W = 1412; $H = 979

# name, theme, page (0 home, 1 options, 2 queue, 3 history)
$shots = @(
    @("download-dark", "dark", 0), @("download-light", "light", 0),
    @("history-dark", "dark", 3), @("history-light", "light", 3),
    @("options-dark", "dark", 1), @("queue-dark", "dark", 2)
)
if ($Theme) { $shots = @(, @("download-$Theme", $Theme.ToLower(), 0)) }

foreach ($s in $shots) {
    $name = $s[0]; $theme = $s[1]; $page = $s[2]
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("mediagrab-shot-" + [guid]::NewGuid())
    New-Item -ItemType Directory $tmp | Out-Null
    $data = Get-Content $demo -Raw | ConvertFrom-Json
    $data.theme = $theme
    [IO.File]::WriteAllText((Join-Path $tmp "data.json"), ($data | ConvertTo-Json -Depth 10))

    $env:MEDIAGRAB_DATA_DIR = $tmp
    $env:SLINT_SCALE_FACTOR = $Scale
    # Software renderer: PrintWindow returns black for GPU windows that are not in front.
    $env:SLINT_BACKEND = "winit-software"
    $env:MEDIAGRAB_START_PAGE = "$page"
    $p = Start-Process -FilePath $exePath -PassThru
    try {
        $deadline = (Get-Date).AddSeconds(20)
        while ($p.MainWindowHandle -eq [IntPtr]::Zero) {
            if ((Get-Date) -gt $deadline) { throw "Main window did not open." }
            Start-Sleep -Milliseconds 200
            $p.Refresh()
        }
        $hwnd = $p.MainWindowHandle
        $r = New-Object RECT
        $r.Right = $W; $r.Bottom = $H
        $style = [W]::GetWindowLong($hwnd, -16)
        $ex = [W]::GetWindowLong($hwnd, -20)
        [W]::AdjustWindowRectEx([ref]$r, $style, $false, $ex) | Out-Null
        # Top-left of the primary screen, topmost so no other window covers it.
        [W]::SetWindowPos($hwnd, [IntPtr](-1), 0, 0, $r.Right - $r.Left, $r.Bottom - $r.Top, 0) | Out-Null
        # Park the cursor off the window so no row shows a hover state.
        [W]::SetCursorPos($r.Right - $r.Left + 200, 200) | Out-Null
        # Let the page entrance and theme fade finish.
        Start-Sleep -Seconds 3

        $c = New-Object RECT
        [W]::GetClientRect($hwnd, [ref]$c) | Out-Null
        if ($c.Right -ne $W -or $c.Bottom -ne $H) { Write-Warning "$name client is $($c.Right)x$($c.Bottom), expected ${W}x${H}." }
        # PrintWindow draws the whole window; crop the client area by the frame offsets.
        $full = New-Object System.Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
        $g = [System.Drawing.Graphics]::FromImage($full)
        $dc = $g.GetHdc()
        [W]::PrintWindow($hwnd, $dc, 2) | Out-Null
        $g.ReleaseHdc($dc); $g.Dispose()
        $bmp = $full.Clone((New-Object System.Drawing.Rectangle (-$r.Left), (-$r.Top), $W, $H), $full.PixelFormat)
        $bmp.Save((Join-Path $outDir "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose(); $full.Dispose()
        Write-Host "Saved $name.png"
    } finally {
        if (-not $p.HasExited) { $p.CloseMainWindow() | Out-Null; if (-not $p.WaitForExit(5000)) { $p.Kill() } }
        Remove-Item Env:MEDIAGRAB_DATA_DIR, Env:SLINT_SCALE_FACTOR, Env:SLINT_BACKEND, Env:MEDIAGRAB_START_PAGE
        Remove-Item -Recurse -Force $tmp
    }
}

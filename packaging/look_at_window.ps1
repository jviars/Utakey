# Open a finished build on Windows as anyone would, and see whether its window
# is what it should be: no title bar, and the top row does the work of one.
#
#   powershell -File packaging/look_at_window.ps1 path\to\Utakey.exe picture.png

param([string]$program, [string]$picture)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct Box { public int Left, Top, Right, Bottom; }
public struct Dot { public int X, Y; }
public static class Desk {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Box box);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Box box);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref Dot dot);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr window, uint what, IntPtr w, IntPtr l);
}
"@
[void][Desk]::SetProcessDPIAware()
$wrong = @()
function Same($what, $is, $wanted) {
    Write-Host "$what`: $is"
    if ($is -ne $wanted) { $script:wrong += "$what should be $wanted and is $is" }
}

$app = Start-Process $program -PassThru
try {
    foreach ($i in 1..40) { Start-Sleep -Milliseconds 500; $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break } }
    $window = $app.MainWindowHandle
    $box = New-Object Box; $page = New-Object Box; $corner = New-Object Dot
    function Measure-Window {
        [void][Desk]::GetWindowRect($window, [ref]$script:box)
        [void][Desk]::GetClientRect($window, [ref]$script:page)
        $script:corner = New-Object Dot
        [void][Desk]::ClientToScreen($window, [ref]$script:corner)
    }
    # what is at this place of the page?
    function At($x, $y) {
        $at = (($script:corner.Y + $y) -shl 16) -bor (($script:corner.X + $x) -band 0xFFFF)
        [int][Desk]::SendMessageW($window, 0x84, [IntPtr]::Zero, [IntPtr]$at)
    }
    # a press on one of the three buttons, and letting go of it
    function Press($button) {
        [void][Desk]::SendMessageW($window, 0xA1, [IntPtr]$button, [IntPtr]::Zero)
        [void][Desk]::SendMessageW($window, 0xA2, [IntPtr]$button, [IntPtr]::Zero)
        Start-Sleep 2
    }
    # the bar goes with the first frame, which takes a while where a program draws
    foreach ($i in 1..60) { Measure-Window; if ($corner.Y -eq $box.Top) { break }; Start-Sleep -Milliseconds 500 }
    Start-Sleep 3
    Measure-Window
    Same "height of a title bar" ($corner.Y - $box.Top) 0
    $scale = [Math]::Max(1, $page.Right / 1440)
    $y = [int](32 * $scale)
    Same "at the close button" (At ($page.Right - [int](31 * $scale)) $y) 20
    Same "at the maximise button" (At ($page.Right - [int](73 * $scale)) $y) 9
    Same "at the minimise button" (At ($page.Right - [int](115 * $scale)) $y) 8
    Same "at the top edge" (At ([int]($page.Right / 2)) 1) 12
    Same "in the page" (At ([int]($page.Right / 2)) ([int]($page.Bottom / 2))) 1

    $w = $box.Right - $box.Left; $h = $box.Bottom - $box.Top
    $image = New-Object System.Drawing.Bitmap $w, $h
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($box.Left, $box.Top, 0, 0, $image.Size)
    $image.Save($picture)

    Press 9
    Same "fills the screen after a press" ([Desk]::IsZoomed($window)) $true
    Measure-Window
    Same "and nothing of it is cut off above" ($corner.Y -ge 0) $true
    Press 9
    Same "is as it was after another" ([Desk]::IsZoomed($window)) $false
    Press 8
    Same "is put away" ([Desk]::IsIconic($window)) $true
    Press 20
    Same "is closed" ($app.WaitForExit(10000)) $true
} finally {
    if (-not $app.HasExited) { $app.Kill() }
}
if ($wrong) { $wrong | ForEach-Object { Write-Host "::warning::$_" }; exit 1 }

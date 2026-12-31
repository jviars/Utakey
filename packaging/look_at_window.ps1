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
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint what, int x, int y, uint more, IntPtr with);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
    delegate bool Visit(IntPtr window, IntPtr what);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr what);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    // the first window of a program that can be seen
    public static IntPtr Find(uint process) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, what) => {
            uint whose;
            GetWindowThreadProcessId(window, out whose);
            if (whose != process || !IsWindowVisible(window)) return true;
            found = window;
            return false;
        }, IntPtr.Zero);
        return found;
    }
}
"@
[void][Desk]::SetProcessDPIAware()
$wrong = @()
function Same($what, $is, $wanted) {
    Write-Host "$what`: $is"
    if ($is -ne $wanted) { $script:wrong += "$what should be $wanted and is $is" }
}

$said = Join-Path ([IO.Path]::GetTempPath()) "utakey-said.txt"
$app = Start-Process $program -PassThru -RedirectStandardError $said
$null = $app.Handle # or it forgets how the program ended
try {
    $window = [IntPtr]::Zero
    foreach ($i in 1..80) { Start-Sleep -Milliseconds 500; $window = [Desk]::Find($app.Id); if ($window -ne [IntPtr]::Zero -or $app.HasExited) { break } }
    if ($window -eq [IntPtr]::Zero) { throw "there is no window. Has it ended? $($app.HasExited), with $($app.ExitCode)" }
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
    # the mouse, counted from the corner of the page
    function Go($x, $y) { [void][Desk]::SetCursorPos($script:corner.X + $x, $script:corner.Y + $y); Start-Sleep -Milliseconds 150 }
    function Down { [Desk]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 80 }
    function Up { [Desk]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 80 }
    function Click($x, $y) { Go $x $y; Down; Up; Start-Sleep 2; Measure-Window }
    function Drag($x, $y, $by, $down) {
        Go $x $y; Down
        foreach ($i in 1..10) { [void][Desk]::SetCursorPos($script:corner.X + $x + $by * $i / 10, $script:corner.Y + $y + $down * $i / 10); Start-Sleep -Milliseconds 60 }
        Up; Start-Sleep 1; Measure-Window
    }
    function Size { "$($script:page.Right) by $($script:page.Bottom)" }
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

    $free = [int]($page.Right * 0.62)
    $at = $box; $was = Size
    # to a corner first, so that there is room to go somewhere
    Drag $free 20 (-$box.Left) (-$box.Top + 10)
    $at = $box
    Drag $free 20 30 20
    Same "moved by its top row" "$($box.Left - $at.Left), $($box.Top - $at.Top)" "30, 20"
    Same "and as large as before" (Size) $was

    foreach ($way in "its button", "a double click") {
        foreach ($large in $true, $false) {
            if ($way -eq "its button") { Click ($page.Right - [int](73 * $scale)) $y } else { Go ([int]($page.Right * 0.62)) 20; Down; Up; Down; Up; Start-Sleep 2; Measure-Window }
            Same "fills the screen after $way" ([Desk]::IsZoomed($window)) $large
            Same "and nothing of it is cut off above" ($corner.Y -ge 0) $true
        }
    }
    Same "as large as before" (Size) $was

    $wide = $page.Right; $tall = $page.Bottom
    Drag ([int]($wide / 2)) 1 0 40
    Same "lower, pulled at its top edge" (Size) "$wide by $($tall - 40)"

    Click ($page.Right - [int](115 * $scale)) $y
    Same "is put away" ([Desk]::IsIconic($window)) $true
    [void][Desk]::ShowWindow($window, 9)
    Start-Sleep 2
    Measure-Window
    Same "is back" (Size) "$wide by $($tall - 40)"
    Click ($page.Right - [int](31 * $scale)) $y
    Same "is closed" ($app.WaitForExit(10000)) $true
    Same "what it says at the end" $app.ExitCode 0
} finally {
    if (-not $app.HasExited) { $app.Kill() }
    Start-Sleep 1
    Get-Content $said
}
if ($wrong) { $wrong | ForEach-Object { Write-Host "::warning::$_" }; exit 1 }

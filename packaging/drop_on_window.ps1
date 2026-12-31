# Drop one file of each kind on a finished build on Windows, with the real mouse,
# and see whether each of them arrives.
#
#   powershell -File packaging/drop_on_window.ps1 path\to\Utakey.exe folder-of-gifts folder-for-pictures

param([string]$program, [string]$gifts, [string]$pictures)
$ErrorActionPreference = "Stop"
. "$PSScriptRoot/desk.ps1"
$wrong = 0
# nothing in it is anybody's
$env:APPDATA = Join-Path ([IO.Path]::GetTempPath()) "utakey-drops"
Remove-Item $env:APPDATA -Recurse -Force -ErrorAction SilentlyContinue
[void](New-Item $env:APPDATA -ItemType Directory)
$data = Join-Path $env:APPDATA "Utakey"

$said = Join-Path ([IO.Path]::GetTempPath()) "utakey-said-drops.txt"
$app = Start-Process $program -PassThru -RedirectStandardError $said
$null = $app.Handle
try {
    $window = [IntPtr]::Zero
    foreach ($i in 1..80) { Start-Sleep -Milliseconds 500; $window = [Desk]::Find($app.Id); if ($window -ne [IntPtr]::Zero -or $app.HasExited) { break } }
    if ($window -eq [IntPtr]::Zero) { throw "there is no window" }
    Start-Sleep 8
    $box = New-Object Box
    [void][Desk]::GetWindowRect($window, [ref]$box)
    $to = [int](($box.Left + $box.Right) / 2), [int](($box.Top + $box.Bottom) / 2)

    function Photograph($name) {
        $image = New-Object System.Drawing.Bitmap ($box.Right - $box.Left), ($box.Bottom - $box.Top)
        [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($box.Left, $box.Top, 0, 0, $image.Size)
        $image.Save("$pictures/$name.png")
    }
    # is there what a gift becomes?
    function Holds($file, $word) { (Test-Path $file) -and (-not $word -or (Get-Content $file -Raw -Encoding UTF8).Contains($word)) }
    function Give($name, $file, $word) {
        $from = Start-Process powershell -PassThru -NoNewWindow -ArgumentList "-STA", "-ExecutionPolicy", "Bypass", "-File", "`"$PSScriptRoot/drag_from.ps1`"", "`"$gifts/$name`""
        $source = [IntPtr]::Zero
        foreach ($i in 1..40) { Start-Sleep -Milliseconds 250; $source = [Desk]::Find($from.Id); if ($source -ne [IntPtr]::Zero) { break } }
        Start-Sleep 1
        [void][Desk]::SetCursorPos(60, 30); Start-Sleep -Milliseconds 200
        [Desk]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 300
        foreach ($i in 1..12) { [void][Desk]::SetCursorPos(60 + ($to[0] - 60) * $i / 12, 30 + ($to[1] - 30) * $i / 12); Start-Sleep -Milliseconds 60 }
        [Desk]::mouse_event(1, 1, 1, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 300
        [Desk]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
        $there = $false
        foreach ($i in 1..24) { Start-Sleep -Milliseconds 250; $there = Holds "$data/$file" $word; if ($there -or $app.HasExited) { break } }
        Start-Sleep 2
        if (-not $from.HasExited) { $from.Kill() }
        Write-Host "$name arrives: $there"
        if (-not $there) { $script:wrong++; Write-Host "::error::$name was dropped and did not arrive" }
        if ($app.HasExited) { throw "the app is gone after $name" }
        Photograph ("drop-" + [IO.Path]::GetExtension($name).TrimStart("."))
    }
    Get-Content "$PSScriptRoot/gifts.txt" -Encoding UTF8 | Where-Object { $_ } | ForEach-Object { $name, $file, $word = $_ -split "\|"; Give $name $file $word }
} finally {
    if (-not $app.HasExited) { $app.Kill() }
    Start-Sleep 1
    Get-Content $said
}
exit [int]($wrong -gt 0)

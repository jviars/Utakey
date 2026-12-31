# A small window to drag a file or a folder out of, the way Explorer lets you:
#
#   powershell -STA -File packaging/drag_from.ps1 a-file

param([string]$file)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$form = New-Object Windows.Forms.Form
$form.Text = "Drag from here"
$form.FormBorderStyle = "None"
$form.StartPosition = "Manual"
$form.Location = New-Object Drawing.Point 0, 0
$form.Size = New-Object Drawing.Size 120, 60
$form.BackColor = "Orange"
$form.TopMost = $true
$form.Add_MouseDown({
    $files = New-Object Collections.Specialized.StringCollection
    [void]$files.Add($file)
    $gift = New-Object Windows.Forms.DataObject
    $gift.SetFileDropList($files)
    $what = $form.DoDragDrop($gift, "Copy")
    Write-Host "let go: $what"
    $form.Close()
})
[void]$form.ShowDialog()

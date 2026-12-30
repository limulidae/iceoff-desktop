# Opens iceoff on a real Windows desktop and takes pictures of it.
$env:ICEOFF_LANG = "zh-TW"
New-Item -ItemType Directory -Force look | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$app = Start-Process target\debug\iceoff.exe -PassThru -RedirectStandardError look\errors.txt
Start-Sleep 12
function Picture($name) {
  $all = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $b = New-Object System.Drawing.Bitmap $all.Width, $all.Height
  [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($all.Location, [System.Drawing.Point]::Empty, $all.Size)
  $b.Save("$PWD\look\$name.png")
}
Picture "1-opened"
$shell = New-Object -ComObject WScript.Shell
$shell.AppActivate($app.Id) | Out-Null
Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait("{DOWN}{END}")
[System.Windows.Forms.SendKeys]::SendWait(" Typed on Windows.")
Start-Sleep 2
Picture "2-typed"
[System.Windows.Forms.SendKeys]::SendWait("^{END}")
Start-Sleep 2
Picture "3-end"
$app.Refresh()
if ($app.HasExited) { Get-Content look\errors.txt; throw "iceoff closed by itself" }
"Memory: $([int]($app.WorkingSet64 / 1MB)) MB"
Stop-Process $app

# Opens iceoff on a real Windows desktop and puts pictures of it into the log, for .github/look/see.py to take out.
$env:ICEOFF_LANG = "zh-TW"
New-Item -ItemType Directory -Force look | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$app = Start-Process target\debug\iceoff.exe -ArgumentList .github\look\contract.iceoff -PassThru -RedirectStandardError look\errors.txt
Start-Sleep 12
function Picture($name) {
  $all = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $b = New-Object System.Drawing.Bitmap $all.Width, $all.Height
  [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($all.Location, [System.Drawing.Point]::Empty, $all.Size)
  $kept = New-Object System.IO.MemoryStream
  $b.Save($kept, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  "PICTURE $name"
  [Convert]::ToBase64String($kept.ToArray()) -split "(.{3000})" | Where-Object { $_ }
  "END"
}
Picture "opened"
if (Test-Path look\printed.bmp) {
  # What a printer made of the same document, during the tests.
  $kept = New-Object System.IO.MemoryStream
  [System.Drawing.Image]::FromFile((Resolve-Path look\printed.bmp)).Save($kept, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  "PICTURE printed"
  [Convert]::ToBase64String($kept.ToArray()) -split "(.{3000})" | Where-Object { $_ }
  "END"
}
$shell = New-Object -ComObject WScript.Shell
$shell.AppActivate($app.Id) | Out-Null
Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait("{DOWN}{END}")
[System.Windows.Forms.SendKeys]::SendWait(" Typed on Windows.")
Start-Sleep 2
Picture "typed"
[System.Windows.Forms.SendKeys]::SendWait("^{END}")
Start-Sleep 2
Picture "end"
[System.Windows.Forms.SendKeys]::SendWait("^{HOME}{DOWN}^j")
Start-Sleep 1
Picture "asking"
[System.Windows.Forms.SendKeys]::SendWait("shorter{ENTER}")
Start-Sleep 2
Picture "asked"
[System.Windows.Forms.SendKeys]::SendWait("{ESC}{ESC}^p")
Start-Sleep 3
Picture "print"
$app.Refresh()
if ($app.HasExited) { Get-Content look\errors.txt; throw "iceoff closed by itself" }
"Memory: $([int]($app.WorkingSet64 / 1MB)) MB"
Stop-Process $app

# The same for a workbook, with its pages before they are printed.
$app = Start-Process target\debug\iceoff.exe -ArgumentList .github\look\orders.xlsx -NoNewWindow -PassThru -RedirectStandardError look\errors2.txt
Start-Sleep 8
$shell.AppActivate($app.Id) | Out-Null
Start-Sleep 1
Picture "book"
[System.Windows.Forms.SendKeys]::SendWait("^p")
Start-Sleep 3
Picture "book print"
$app.Refresh()
if ($app.HasExited) { Get-Content look\errors2.txt; throw "iceoff closed by itself" }
Stop-Process $app

# And a presentation, while it is shown.
$app = Start-Process target\debug\iceoff.exe -ArgumentList .github\look\talk.pptx -NoNewWindow -PassThru -RedirectStandardError look\errors3.txt
Start-Sleep 8
$shell.AppActivate($app.Id) | Out-Null
Start-Sleep 1
Picture "deck"
[System.Windows.Forms.SendKeys]::SendWait("{F5}")
Start-Sleep 3
[System.Windows.Forms.SendKeys]::SendWait("{RIGHT}")
Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait("{RIGHT}")
Start-Sleep 1
Picture "deck shown"
[System.Windows.Forms.SendKeys]::SendWait("s")
Start-Sleep 3
Picture "deck speaker"
[System.Windows.Forms.SendKeys]::SendWait("{ESC}")
Start-Sleep 2
Picture "deck after"
$app.Refresh()
if ($app.HasExited) { Get-Content look\errors3.txt; throw "iceoff closed by itself" }
Stop-Process $app

# Installs iceoff on a real Windows, updates it while it runs, has an update fail, and removes it again: all with the mouse and the keys,
# as a person would. windows.ps1 ONE TWO, two folders with one build each. Pictures go into the log, for .github/look/see.py to take out.
param($one, $two)
$ErrorActionPreference = "Stop"
$env:ICEOFF_LANG = "zh-TW"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Screen {
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, R_, B; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out R r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w, ref P p);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int width, int height, bool draw);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint what, int x, int y, uint data, UIntPtr extra);
  // Counted from the right where x is less than nothing, and from the bottom where y is.
  public static void Press(IntPtr w, int x, int y) {
    R r; GetClientRect(w, out r);
    P p = new P { X = x < 0 ? r.R_ + x : x, Y = y < 0 ? r.B + y : y };
    ClientToScreen(w, ref p);
    SetForegroundWindow(w);
    At(p.X, p.Y);
  }
  public static void At(int x, int y) {
    SetCursorPos(x, y); System.Threading.Thread.Sleep(150);
    mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
  }
}
"@
[Screen]::SetProcessDPIAware() | Out-Null
$failed = @()
function Check($what, $is) { if ($is) { "ok      $what" } else { "FAILED  $what"; $script:failed += $what } }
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
function All { @(Get-Process | Where-Object { $_.ProcessName -like "iceoff*" }) }
# The window of an iceoff, once it is there.
function Window($path) {
  foreach ($i in 1..60) {
    $p = All | Where-Object { $_.Path -eq $path -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    if ($p) { Start-Sleep 2; return $p.MainWindowHandle }
    Start-Sleep -Milliseconds 500
  }
  Picture "no window" | Out-Host
  throw "No window of $path"
}
function Build { (Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\iceoff -ErrorAction SilentlyContinue).Build }
function Send-Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys) }

$place = "$env:LOCALAPPDATA\Programs\iceoff\iceoff.exe"
$log = "$env:LOCALAPPDATA\iceoff\install.log"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\iceoff.lnk"
$papers = "$([Environment]::GetFolderPath('MyDocuments'))\iceoff"
$loads = "$env:USERPROFILE\Downloads"
New-Item -ItemType Directory -Force $loads, $papers | Out-Null
Copy-Item .github\look\contract.iceoff "$papers\contract.iceoff"
$first = [int64](Get-Content "$one\latest.json" -Raw | ConvertFrom-Json).build
$second = [int64](Get-Content "$two\latest.json" -Raw | ConvertFrom-Json).build
Copy-Item "$one\iceoff-windows-x64.exe" "$loads\iceoff-windows-x64.exe"
# As a browser would leave it.
Set-Content "$loads\iceoff-windows-x64.exe" -Stream Zone.Identifier "[ZoneTransfer]`r`nZoneId=3"
# Opens what was downloaded, as from its folder. As long as iceoff has no signature, Windows warns, which is shown here and answered with
# no. What comes after is tried with a file that Windows does not know to be from elsewhere.
function Load {
  $file = "$loads\iceoff-windows-x64.exe"
  if (Get-Item $file -Stream Zone.Identifier -ErrorAction SilentlyContinue) {
    Start-Process explorer.exe $file
    Start-Sleep 6
    Picture "what Windows says" | Out-Host
    # "Don't run". The warning lies in the middle of what is left of the screen above the bar, and takes no keys.
    $room = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    [Screen]::At($room.Width / 2 + 191, ($room.Height - 48) / 2 + 191)
    Start-Sleep 2
    Picture "after saying no" | Out-Host
    Unblock-File $file
  }
  Start-Process $file
}

try {
"--- What was downloaded is opened"
Load
$w = Window "$loads\iceoff-windows-x64.exe"
Picture "install"
Check "nothing is installed before anybody says so" (-not (Test-Path $place))
[Screen]::Press($w, 220, -88)
Start-Sleep 5
Picture "installed"
Check "the program is in its place" (Test-Path $place)
Check "it is not marked as downloaded" (-not (Get-Item $place -Stream Zone.Identifier -ErrorAction SilentlyContinue))
Check "it is in the Start menu" (Test-Path $menu)
Check "Windows lists it, with its build" ((Build) -eq $first)
[Screen]::Press($w, 220, -88)
$w = Window $place
[Screen]::MoveWindow($w, 0, 0, 1010, 720, $true) | Out-Null
Start-Sleep 1
Picture "opened"
Check "only the one in its place runs" ((All).Count -eq 1)
winget list --id iceoff --accept-source-agreements 2>$null | Select-Object -Last 3

"--- A document is opened from its folder while iceoff runs"
Copy-Item .github\look\report.iceoff "$papers\report.iceoff"
Start-Process "$papers\report.iceoff"
Start-Sleep 6
Picture "second document"
Check "still one iceoff" ((All).Count -eq 1)
All | Stop-Process
Start-Sleep 1

"--- There is a new one"
$python = (Get-Command python).Source
New-Item -ItemType Directory -Force give\none, give\broken, give\cut | Out-Null
Copy-Item "$env:WINDIR\System32\hostname.exe" give\broken\iceoff-windows-x64.exe
& $python pack\latest.py ($second + 5) give\broken
Copy-Item "$two\iceoff-windows-x64.exe" give\cut\iceoff-windows-x64.exe
& $python pack\latest.py ($second + 5) give\cut
$cut = [System.IO.File]::Open((Resolve-Path give\cut\iceoff-windows-x64.exe), "Open"); $cut.SetLength(9000000); $cut.Close()
Copy-Item -Recurse $two give\new
$serve = Start-Process $python -ArgumentList pack\try\serve.py, give, 8123 -PassThru -WindowStyle Hidden

function Start-With($from) {
  $env:ICEOFF_FROM = "http://127.0.0.1:8123/$from/"
  Start-Process $place -ArgumentList "`"$papers\contract.iceoff`""
  $w = Window $place
  [Screen]::MoveWindow($w, 0, 0, 1010, 720, $true) | Out-Null
  [Screen]::SetForegroundWindow($w) | Out-Null
  Start-Sleep 6
  $w
}
"--- One that is not whole"
$w = Start-With "cut"
Picture "there is a new one"
[Screen]::Press($w, -335, 24); Start-Sleep 1
Picture "what is new"
[Screen]::Press($w, -210, 135); Start-Sleep 6
Picture "not whole"
Check "it stays as it was" ((Build) -eq $first -and (All).Count -eq 1)
All | Stop-Process; Start-Sleep 1

"--- One that does not start"
$w = Start-With "broken"
[Screen]::Press($w, 400, 400); Send-Keys "{END} kept-1"
[Screen]::Press($w, -335, 24); Start-Sleep 1
[Screen]::Press($w, -210, 135); Start-Sleep 9
Picture "does not start"
Check "the old one is back" ((Get-FileHash $place).Hash -eq (Get-FileHash "$one\iceoff-windows-x64.exe").Hash)
Check "what was typed is there" ((Get-Content "$papers\contract.iceoff" -Raw) -match "kept-1")
Send-Keys "{ESC}"; [Screen]::Press($w, 400, 400); Send-Keys "{END} kept-2"; Start-Sleep 2
Check "it can be written on" ((Get-Content "$papers\contract.iceoff" -Raw) -match "kept-2")
All | Stop-Process; Start-Sleep 1

"--- A good one"
$w = Start-With "new"
[Screen]::Press($w, 400, 400); Send-Keys "{END} kept-3"
$before = (All)[0].Id
[Screen]::Press($w, -335, 24); Start-Sleep 1
[Screen]::Press($w, -210, 190); Start-Sleep 1
Picture "changing"
Start-Sleep 9
Picture "changed"
Check "the new one runs, and only that" ((All).Count -eq 1 -and (All)[0].Id -ne $before)
Check "it is the new one" ((Get-FileHash $place).Hash -eq (Get-FileHash "$two\iceoff-windows-x64.exe").Hash)
Check "Windows knows it" ((Build) -eq $second)
Check "what was typed is there" ((Get-Content "$papers\contract.iceoff" -Raw) -match "kept-3")
Start-Sleep 6
Check "nothing is left lying about" ((Get-ChildItem (Split-Path $place)).Count -eq 1 -and -not (Test-Path "$env:LOCALAPPDATA\iceoff\new"))
All | Stop-Process; Start-Sleep 1
$env:ICEOFF_FROM = "http://127.0.0.1:8123/none/"

"--- The old download is opened again"
Load
$w = Window "$loads\iceoff-windows-x64.exe"
Picture "opened again"
[Screen]::Press($w, 220, -88)
$w = Window $place
Check "the new one stays" ((Get-FileHash $place).Hash -eq (Get-FileHash "$two\iceoff-windows-x64.exe").Hash)
All | Stop-Process; Start-Sleep 1

"--- Word has a document open"
Copy-Item .github\look\contract.docx "$papers\word.docx"
Start-Process $place -ArgumentList "`"$papers\word.docx`""
$w = Window $place
[Screen]::MoveWindow($w, 0, 0, 1010, 720, $true) | Out-Null
Start-Sleep 1
$held = [System.IO.File]::Open("$papers\word.docx", "Open", "ReadWrite", "Read")
[Screen]::Press($w, 400, 400); Send-Keys "{END} kept-4"; Start-Sleep 2
Picture "Word has it open"
[Screen]::Press($w, -22, 24); Start-Sleep 2
Picture "kept beside it"
Check "it stays open and says so" ((All).Count -eq 1)
Check "it is kept beside it" (Test-Path "$papers\word 2.docx")
[Screen]::Press($w, -22, 24); Start-Sleep 3
Check "then it closes" ((All).Count -eq 0)
$held.Close()

"--- It is removed"
$remove = (Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\iceoff).UninstallString
$remove
Start-Process $place -ArgumentList "--remove"
$w = Window $place
Picture "remove"
[Screen]::Press($w, 220, -88); Start-Sleep 5
Picture "removed"
[Screen]::Press($w, 220, -88); Start-Sleep 6
Check "the program is gone" (-not (Test-Path (Split-Path $place)))
Check "it is not in the Start menu" (-not (Test-Path $menu))
Check "Windows does not list it" (-not (Build))
Check "nothing opens with it any more" (-not (Test-Path HKCU:\Software\Classes\iceoff.document))
# Windows looks through a program it has just seen for a while, and holds on to it as long.
foreach ($i in 1..30) { if (Get-ChildItem $env:TEMP -Filter "iceoff-removed*") { Start-Sleep 2 } }
Check "nothing of it is left in the folder for what is thrown away" (-not (Get-ChildItem $env:TEMP -Filter "iceoff-removed*"))
Check "the documents are there" ((Test-Path "$papers\contract.iceoff") -and (Test-Path "$papers\word 2.docx"))

"--- By a program that installs others"
Unblock-File "$loads\iceoff-windows-x64.exe"
$p = Start-Process "$loads\iceoff-windows-x64.exe" -ArgumentList "--install", "--quiet" -PassThru -Wait
Check "it is installed without a window" ($p.ExitCode -eq 0 -and (Test-Path $place))
$p = Start-Process $place -ArgumentList "--remove", "--quiet" -PassThru -Wait
Start-Sleep 1
Check "and removed" ($p.ExitCode -eq 0 -and -not (Test-Path (Split-Path $place)))
} catch { Picture "where it stopped"; "$_"; $_.ScriptStackTrace; $failed += "$_" }
"--- What iceoff wrote down"
if (Test-Path $log) { Get-Content $log }
if ($serve) { Stop-Process $serve }
if ($failed) { "`n$($failed.Count) FAILED:"; $failed; exit 1 }
"All of it works."

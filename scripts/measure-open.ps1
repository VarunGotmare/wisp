<#
  Measures how fast each Kit surface opens, using Kit's own KIT_TRACE log.

    pwsh scripts/measure-open.ps1 -Exe src-tauri\target\release\kit.exe -Runs 12

  Starts Kit with KIT_TRACE=1 and --trace, drives the launcher (Alt+Space), the tray
  flyout (`kit.exe --flyout`), Settings (`kit.exe --settings`), an Explorer
  window and a file dialog (the docked bar), and prints the median / worst
  time of every step after its trigger. Run it on an idle desktop: it sends real
  key presses. Stop any other Kit first (only one runs at a time).
#>
param(
  [string]$Exe = "src-tauri\target\release\kit.exe",
  [int]$Runs = 12,
  [string]$Out = (Join-Path $env:TEMP "kit-measure")
)
$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$log = Join-Path $Out "trace.log"
Remove-Item $log -ErrorAction SilentlyContinue

Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Keys {
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  public static void Down(byte vk) { keybd_event(vk, 0, 0, UIntPtr.Zero); }
  public static void Up(byte vk) { keybd_event(vk, 0, 2, UIntPtr.Zero); }
  public static void Chord(byte mod, byte key) { Down(mod); Down(key); Up(key); Up(mod); }
  public static void Tap(byte key) { Down(key); Up(key); }
}
"@
$ALT = 0x12; $SPACE = 0x20; $ESC = 0x1B

function Wait-Ms($ms) { Start-Sleep -Milliseconds $ms }

$env:KIT_TRACE = "1"
$env:KIT_TRACE_FILE = $log
$kit = Start-Process $Exe -ArgumentList "--trace" -PassThru
Wait-Ms 7000

function Kit-Memory {
  $web = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
    Where-Object { $_.CommandLine -like "*app.kit.launcher*" }
  $procs = @(Get-Process -Id $kit.Id) + @($web | ForEach-Object { Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue })
  [pscustomobject]@{
    Processes = $procs.Count
    PrivateMB = [math]::Round(($procs | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB, 0)
    WorkingSetMB = [math]::Round(($procs | Measure-Object WorkingSet64 -Sum).Sum / 1MB, 0)
  }
}
$idle = Kit-Memory

# Launcher: Alt+Space opens, Alt+Space again hides.
for ($i = 0; $i -lt $Runs; $i++) {
  [Keys]::Chord($ALT, $SPACE); Wait-Ms 500
  [Keys]::Tap(0x41); Wait-Ms 300   # a letter typed right after opening must arrive
  [Keys]::Chord($ALT, $SPACE); Wait-Ms 500
}
# Flyout: opened from the command line, closed with Esc.
for ($i = 0; $i -lt $Runs; $i++) {
  Start-Process $Exe "--flyout" | Out-Null; Wait-Ms 1500
  [Keys]::Tap($ESC); Wait-Ms 500
}
# Settings: first open builds (or shows) the window; later ones reopen it.
for ($i = 0; $i -lt [math]::Min($Runs, 6); $i++) {
  Start-Process $Exe "--settings" | Out-Null; Wait-Ms 2500
  [Keys]::Chord($ALT, 0x73); Wait-Ms 100   # Alt+F4 closes it
  Wait-Ms 600
}
$afterSettings = Kit-Memory

# Docked bar on an Explorer window, then the hotkey focusing it.
$shell = New-Object -ComObject Shell.Application
for ($i = 0; $i -lt $Runs; $i++) {
  Start-Process explorer.exe "C:\Windows" | Out-Null; Wait-Ms 1800
  [Keys]::Chord($ALT, $SPACE); Wait-Ms 500   # focuses the bar
  [Keys]::Tap(0x41); Wait-Ms 300
  [Keys]::Tap($ESC); Wait-Ms 300
  foreach ($w in $shell.Windows()) { if ($w.LocationURL -like "*Windows*") { $w.Quit() } }
  Wait-Ms 800
}
# Docked bar on a file dialog.
for ($i = 0; $i -lt $Runs; $i++) {
  $dlg = Start-Process powershell -ArgumentList "-NoProfile", "-STA", "-Command",
    "Add-Type -AssemblyName System.Windows.Forms; (New-Object Windows.Forms.OpenFileDialog).ShowDialog() | Out-Null" -PassThru
  Wait-Ms 2500
  Stop-Process -Id $dlg.Id -Force -ErrorAction SilentlyContinue
  Wait-Ms 800
}

Get-Process ([IO.Path]::GetFileNameWithoutExtension($Exe)) -ErrorAction SilentlyContinue | Stop-Process -Force

# One row per (surface, step): median and worst milliseconds after the trigger.
$rows = Get-Content $log | ForEach-Object {
  $f = $_ -split "`t"
  if ($f.Count -ge 3 -and $f[1] -match '^[0-9.]+$') {
    [pscustomobject]@{ Surface = $f[0]; Ms = [double]$f[1]; Step = $f[2] }
  }
} | Where-Object { $_.Step -notlike "trigger:*" }
"Idle memory (Kit + its WebView2 processes): $($idle.Processes) processes, private $($idle.PrivateMB) MB, working set $($idle.WorkingSetMB) MB"
"After Settings was used: $($afterSettings.Processes) processes, private $($afterSettings.PrivateMB) MB, working set $($afterSettings.WorkingSetMB) MB"
$rows | Group-Object Surface, Step | ForEach-Object {
  $v = $_.Group.Ms | Sort-Object
  [pscustomobject]@{
    Surface = $_.Group[0].Surface
    Step = $_.Group[0].Step
    N = $v.Count
    First = $_.Group[0].Ms
    Median = $v[[int][math]::Floor(($v.Count - 1) / 2)]
    Worst = $v[-1]
  }
} | Sort-Object Surface, Median | Format-Table -AutoSize
"Raw log: $log"

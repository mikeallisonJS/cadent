# usage: ring.ps1 -Exe <cadent-settings.exe> -Tag <name> [-Out <folder>]
# Captures the keyboard focus ring on a button, a text field, a combo box and a tab, in light and in dark. It opens the settings window on a
# scratch data directory, and sends Tab into that window only: after two minutes with nobody at the machine, with that window's process
# checked as the foreground immediately before each key, and stopping if anybody else touches the machine. Nothing writes the clipboard.
# Each capture is the window's own pixels (PrintWindow), cut to the focused control and 28 pixels around it.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Tag, [string]$S = 'C:\Users\djmik\cadent-bench-scratch\rs-win', [string]$Out = '', [int]$IdleFirst = 120)
if (-not $Out) { $Out = "$S\out\ring" }; New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class R {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  public struct RECT { public int L, T, R, B; }
  public static uint Front() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
}
'@
[void][R]::SetProcessDpiAwarenessContext([IntPtr](-4))
$c = "$S\target\release\cadent.exe"; $script:mine = $null
function Idle { [double](& $c idle-seconds | Out-String) }
function Alone { -not $script:mine -or (Idle) -ge ((Get-Date) - $script:mine).TotalSeconds - 1.5 }
if ((Idle) -lt $IdleFirst) { "someone has been at the machine in the last $IdleFirst s; nothing was run"; exit 3 }
$data = "$S\data-ring"; if ($data -notlike '*scratch*') { throw 'not scratch' }
if (Test-Path $data) { Remove-Item -Recurse -Force $data }; New-Item -ItemType Directory $data | Out-Null
'{"setup_complete": true}' | Set-Content "$data\config.json" -Encoding utf8NoBOM
'{"terms": ["Kubernetes"]}' | Set-Content "$data\vocabulary.json" -Encoding utf8NoBOM
$wanted = [ordered]@{ hotkeys = @('Tab', 'ComboBox'); vocabulary = @('Edit', 'Button') }
foreach ($look in 'light', 'dark') { foreach ($pane in $wanted.Keys) {
  $env:CADENT_UI_LOOK = $look; $env:CADENT_UI_NO_MIC = '1'; $env:CADENT_UI_AT = '60,60'
  $p = Start-Process $Exe -ArgumentList '--data-dir', $data, '--window', 'settings', '--pane', $pane -PassThru
  Remove-Item env:CADENT_UI_LOOK, env:CADENT_UI_NO_MIC, env:CADENT_UI_AT
  $n = 0; do { Start-Sleep -Milliseconds 200; $p.Refresh(); $n++ } while ($p.MainWindowHandle -eq 0 -and $n -lt 50); Start-Sleep -Milliseconds 800
  # A window started from a script is not always given the foreground. Its own window is asked to take the focus, through UI Automation.
  if ([R]::Front() -ne $p.Id -and (Alone)) { try { [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle).SetFocus() } catch {}; Start-Sleep -Milliseconds 500 }
  $left = [Collections.Generic.List[string]]$wanted[$pane]
  foreach ($press in 1..12) {
    if ($left.Count -eq 0) { break }
    if (-not (Alone)) { "$Tag $look $pane`: someone touched the machine; stopped"; break }
    if ([R]::Front() -ne $p.Id) { "$Tag $look $pane`: the settings window does not have the focus; no key was sent"; break }
    [Windows.Forms.SendKeys]::SendWait('{TAB}'); $script:mine = Get-Date; Start-Sleep -Milliseconds 350
    $f = [Windows.Automation.AutomationElement]::FocusedElement
    if ($f.Current.ProcessId -ne $p.Id) { continue }
    $type = $f.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''; if ($type -eq 'TabItem') { $type = 'Tab' }
    if (-not $left.Contains($type)) { "  (passed $type '$($f.Current.Name)')"; continue }
    [void]$left.Remove($type)
    $w = New-Object R+RECT; [void][R]::GetWindowRect($p.MainWindowHandle, [ref]$w); $b = $f.Current.BoundingRectangle
    $bmp = New-Object Drawing.Bitmap ($w.R - $w.L), ($w.B - $w.T); $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc(); [void][R]::PrintWindow($p.MainWindowHandle, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose()
    $m = 28; $x = [Math]::Max(0, [int]$b.X - $w.L - $m); $y = [Math]::Max(0, [int]$b.Y - $w.T - $m)
    $cw = [Math]::Min($bmp.Width - $x, [int]$b.Width + 2 * $m); $ch = [Math]::Min($bmp.Height - $y, [int]$b.Height + 2 * $m)
    $cut = $bmp.Clone((New-Object Drawing.Rectangle $x, $y, $cw, $ch), $bmp.PixelFormat); $file = "$Out\$Tag-$look-$($type.ToLower()).png"; $cut.Save($file); $cut.Dispose(); $bmp.Dispose()
    "$Tag $look $type '$($f.Current.Name)': control $([int]$b.Width)x$([int]$b.Height), saved $file"
  }
  if ($left.Count) { "$Tag $look $pane`: not reached: $($left -join ', ')" }
  Stop-Process -Id $p.Id; $p.WaitForExit()
} }
'left running: ' + @(Get-Process cadent-settings -ErrorAction SilentlyContinue).Count

# usage: ui.ps1 -Exe <cadent-settings.exe> -Data <scratch data dir> [-Window settings|wizard|history] [-Pane name] [-Look dark|light|contrast]
#               [-Png file] [-Uia file] [-Do "id,n,text;..."] [-Step n] [-Scale 1.5] [-Stay seconds]
# Opens one of Cadent's windows on a scratch data directory, without activating it, and reports: time to a window, whether it took the
# focus, a capture of its own pixels, its UI Automation tree, its memory while open, and whether anything is left after it closes.
# It sends no input: the capture is PrintWindow, which reads a window wherever it is, and the tree is read through UI Automation.
# With -Today <python.exe> -TodayScript <today_ui.py> it opens today's window of the same kind instead, on the same scratch directory, for the same tree.
param([string]$Exe, [string]$Data, [string]$Window = 'settings', [string]$Pane = '', [string]$Look = 'dark', [string]$Png = '', [string]$Uia = '',
  [string]$Do = '', [string]$Step = '', [string]$Scale = '', [int]$Stay = 0, [string]$At = '60,60', [int]$Settle = 700,
  [string]$Today = '', [string]$TodayScript = '', [int]$TodayIndex = 0)
Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class U {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  public struct RECT { public int L, T, R, B; }
  public static IntPtr Find(uint pid, string titlePart) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { var s = new StringBuilder(256); GetWindowTextW(h, s, 256); if (s.ToString().Contains(titlePart)) { found = h; return false; } } return true; }, IntPtr.Zero);
    return found;
  }
}
'@
[void][U]::SetProcessDpiAwarenessContext([IntPtr](-4))
function Memory($id) {
  $r = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$id"
  if ($r) { 'private_ws={0:N1} ws={1:N1} commit={2:N1} MiB' -f ($r.WorkingSetPrivate / 1MB), ($r.WorkingSet / 1MB), ($r.PrivateBytes / 1MB) } else { 'gone' }
}
function Capture($h, $path) {
  $r = New-Object U+RECT; [void][U]::GetWindowRect($h, [ref]$r)
  $bmp = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  $ok = [U]::PrintWindow($h, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose(); $bmp.Save($path); $size = "$($bmp.Width)x$($bmp.Height)"; $bmp.Dispose()
  "captured=$ok $size at $([U]::GetDpiForWindow($h)) dpi"
}
function Describe($e, $depth, $lines) {
  if ($lines.Count -gt 900 -or $depth -gt 16) { return }
  $c = $e.Current; $patterns = @($e.GetSupportedPatterns() | ForEach-Object { $_.ProgrammaticName -replace 'PatternIdentifiers.Pattern', '' })
  $state = ''
  try { $t = $e.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern); $state = " toggle=$($t.Current.ToggleState)" } catch {}
  try { $v = $e.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern); $state += " value='$($v.Current.Value)'" } catch {}
  try { $s = $e.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern); if ($s.Current.IsSelected) { $state += ' selected' } } catch {}
  try { $rv = $e.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern); $state += " range=$($rv.Current.Value)[$($rv.Current.Minimum)..$($rv.Current.Maximum)]" } catch {}
  $lines.Add(('{0}{1} "{2}"{3}{4}{5}{6}{7}' -f ('  ' * $depth), ($c.ControlType.ProgrammaticName -replace 'ControlType.', ''), $c.Name, $state,
    $(if ($c.HelpText) { " help='$($c.HelpText)'" } else { '' }), $(if ($c.IsKeyboardFocusable) { ' focusable' } else { '' }), $(if (-not $c.IsEnabled) { ' disabled' } else { '' }),
    $(if ($patterns) { " [$($patterns -join ',')]" } else { '' })))
  $child = [Windows.Automation.TreeWalker]::ControlViewWalker.GetFirstChild($e)
  while ($child) { Describe $child ($depth + 1) $lines; $child = [Windows.Automation.TreeWalker]::ControlViewWalker.GetNextSibling($child) }
}
$env:CADENT_DATA_DIR = $Data; $env:CADENT_UI_LOOK = $Look; $env:CADENT_UI_NO_MIC = '1'; $env:CADENT_UI_NO_ACTIVATE = '1'; $env:CADENT_UI_AT = $At
$env:CADENT_UI_QUIT_AFTER = "$($Stay + 2)"; $env:CADENT_UI_DO = $Do; $env:CADENT_UI_STEP = $Step; $env:CADENT_UI_SCALE = $Scale
$arguments = @('--window', $Window); if ($Pane) { $arguments += @('--pane', $Pane) }
$front = [U]::GetForegroundWindow()
$sw = [Diagnostics.Stopwatch]::StartNew()
if ($Today) { $p = Start-Process -FilePath $Today -ArgumentList @($TodayScript, $Data, $Window, $TodayIndex, ($Stay + 5)) -PassThru -WindowStyle Hidden -WorkingDirectory (Resolve-Path "$TodayScript\..\..\..\..").Path; $Settle = 3000 }
else { $p = Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru }
$h = [IntPtr]::Zero; $owner = $p.Id
while ($h -eq [IntPtr]::Zero -and $sw.Elapsed.TotalSeconds -lt 30) {
  Start-Sleep -Milliseconds 10; $h = [U]::Find($p.Id, 'Cadent')
  if ($Today -and $h -eq [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 300
    foreach ($child in @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)")) { $h = [U]::Find($child.ProcessId, 'Cadent'); if ($h -ne [IntPtr]::Zero) { $owner = $child.ProcessId; break } }
  }
}
$shown = $sw.Elapsed.TotalMilliseconds
Start-Sleep -Milliseconds $Settle
$line = '{0} {1} {2}: window after {3:N0} ms; foreground changed: {4}' -f $Window, $Pane, $Look, $shown, ([U]::GetForegroundWindow() -ne $front)
if ($Png) { $line += '; ' + (Capture $h $Png) }
$line += '; ' + (Memory $owner)
if ($Uia) {
  $lines = New-Object 'System.Collections.Generic.List[string]'
  Describe ([Windows.Automation.AutomationElement]::FromHandle($h)) 0 $lines
  $lines | Set-Content $Uia -Encoding UTF8
  $line += "; UI Automation elements: $($lines.Count); after the tree was read: $(Memory $owner)"
}
$line
if ($Stay -gt 0) { Start-Sleep $Stay }
Wait-Process -Id $p.Id -Timeout 30 -ErrorAction SilentlyContinue
"  after close: process alive=$([bool](Get-Process -Id $p.Id -ErrorAction SilentlyContinue))"

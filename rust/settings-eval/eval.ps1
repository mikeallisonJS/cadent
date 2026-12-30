# usage: eval.ps1 -Bin <dir with the three executables> -Out <dir for captures and trees>
# Opens each candidate's General page in three palettes, one at a time. For each: time to a window, a capture of the window's own pixels,
# memory of its process tree while open, and whether anything is left after it closes. Once per candidate: its UI Automation tree.
# It sends no input and takes no focus: the capture is PrintWindow, which reads a window wherever it is in the stack.
param([string]$Bin, [string]$Out)
Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class E {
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
[void][E]::SetProcessDpiAwarenessContext([IntPtr](-4))
New-Item -ItemType Directory -Force $Out | Out-Null
function Tree($id) { $id; Get-CimInstance Win32_Process -Filter "ParentProcessId=$id" | ForEach-Object { Tree $_.ProcessId } }
function Memory($id) {
  $ids = @(Tree $id); $p = 0; $w = 0; $c = 0
  foreach ($i in $ids) { $r = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$i"; if ($r) { $p += $r.WorkingSetPrivate; $w += $r.WorkingSet; $c += $r.PrivateBytes } }
  'processes={0} private_ws={1:N1} ws={2:N1} commit={3:N1} MiB' -f $ids.Count, ($p / 1MB), ($w / 1MB), ($c / 1MB)
}
function Capture($h, $path) {
  $r = New-Object E+RECT; [void][E]::GetWindowRect($h, [ref]$r)
  $bmp = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  $ok = [E]::PrintWindow($h, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose(); $bmp.Save($path); $size = "$($bmp.Width)x$($bmp.Height)"; $bmp.Dispose()
  "captured=$ok $size at $([E]::GetDpiForWindow($h)) dpi"
}
function Describe($e, $depth, $lines) {
  if ($lines.Count -gt 400 -or $depth -gt 14) { return }
  $c = $e.Current; $patterns = @($e.GetSupportedPatterns() | ForEach-Object { $_.ProgrammaticName -replace 'PatternIdentifiers.Pattern', '' })
  $state = ''
  try { $t = $e.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern); $state = " toggle=$($t.Current.ToggleState)" } catch {}
  try { $v = $e.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern); $state += " value='$($v.Current.Value)'" } catch {}
  $lines.Add(('{0}{1} "{2}"{3}{4}{5}{6}' -f ('  ' * $depth), ($c.ControlType.ProgrammaticName -replace 'ControlType.', ''), $c.Name, $state,
    $(if ($c.HelpText) { " help='$($c.HelpText)'" } else { '' }), $(if ($c.IsKeyboardFocusable) { ' focusable' } else { '' }), $(if ($patterns) { " [$($patterns -join ',')]" } else { '' })))
  $child = [Windows.Automation.TreeWalker]::ControlViewWalker.GetFirstChild($e)
  while ($child) { Describe $child ($depth + 1) $lines; $child = [Windows.Automation.TreeWalker]::ControlViewWalker.GetNextSibling($child) }
}
foreach ($kit in 'slint', 'egui', 'webview') {
  "== $kit ($('{0:N1}' -f ((Get-Item "$Bin\cadent-settings-$kit.exe").Length / 1MB)) MiB)"
  foreach ($theme in 'dark', 'light', 'contrast') {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath "$Bin\cadent-settings-$kit.exe" -ArgumentList $theme, '14' -PassThru
    $h = [IntPtr]::Zero; while ($h -eq [IntPtr]::Zero -and $sw.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 25; $h = [E]::Find($p.Id, 'Cadent Settings') }
    $shown = $sw.Elapsed.TotalMilliseconds
    Start-Sleep 5
    $line = '  {0,-8} window after {1:N0} ms; took the focus: {2}; {3}; {4}' -f $theme, $shown, ([E]::GetForegroundWindow() -eq $h), (Capture $h "$Out\$kit-$theme.png"), (Memory $p.Id)
    if ($theme -eq 'dark') {
      $lines = New-Object 'System.Collections.Generic.List[string]'
      Describe ([Windows.Automation.AutomationElement]::FromHandle($h)) 0 $lines
      $lines | Set-Content "$Out\$kit-uia.txt" -Encoding UTF8
      $line += "; UI Automation elements: $($lines.Count)"
      Start-Sleep 1; $line += "; after the tree was read: $(Memory $p.Id)"
    }
    $line
    Wait-Process -Id $p.Id -Timeout 30 -ErrorAction SilentlyContinue; Start-Sleep 1
    "           after close: process alive=$([bool](Get-Process -Id $p.Id -ErrorAction SilentlyContinue)); webview processes left=$(@(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like '*cadent-settings-webview*' }).Count)"
  }
}

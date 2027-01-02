# usage: pill.ps1   shows the pill in each state through events, and reads the window back: place, size, styles, and a capture of its own rectangle
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public struct RECT { public int L, T, R, B; }
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr](-4))
function Pill($ownerPid) { $h = [IntPtr]::Zero; do { $h = [W]::FindWindowExW([IntPtr]::Zero, $h, 'CadentPill', [NullString]::Value); $p = 0; [void][W]::GetWindowThreadProcessId($h, [ref]$p) } while ($h -ne [IntPtr]::Zero -and $p -ne $ownerPid); $h }
function Probe($name, $ownerPid) {
  $h = Pill $ownerPid; $r = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$r)
  $ex = [W]::GetWindowLongPtrW($h, -20).ToInt64(); $visible = [W]::IsWindowVisible($h)
  $line = '{0}: visible={1} at=({2},{3}) size={4}x{5} click_through={6} no_activate={7} topmost={8} has_focus={9}' -f $name, $visible, $r.L, $r.T, ($r.R - $r.L), ($r.B - $r.T), [bool]($ex -band 0x20), [bool]($ex -band 0x8000000), [bool]($ex -band 0x8), ([W]::GetForegroundWindow() -eq $h)
  if ($visible -and $r.R -gt $r.L) {
    $bmp = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size); $bmp.Save("$S\out\pill-$name.png"); $g.Dispose(); $bmp.Dispose()
  }
  $line
}
function Hold($id, $ms) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds $ms }
$common = @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'}
$id = & "$PSScriptRoot\run.ps1" -Data cpu -Clip 06 -Tag 'pill' -Env $common
Start-Sleep 4
Hold $id 700; Probe 'recording' $id
& $c signal $id up | Out-Null; Start-Sleep -Milliseconds 150; Probe 'transcribing' $id
Start-Sleep -Milliseconds 900; Probe 'failure' $id
Start-Sleep 3; Probe 'after' $id
& $c signal $id pause | Out-Null; Start-Sleep -Milliseconds 300; & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 300; Probe 'paused' $id
Start-Sleep 2; Probe 'after-paused' $id
& $c signal $id pause | Out-Null; Start-Sleep -Milliseconds 300
& $c signal $id quit | Out-Null; Start-Sleep 2
'-- a place from config.json (a quarter across, a tenth down), light theme'
$id = & "$PSScriptRoot\run.ps1" -Data anchor -Clip 03 -Tag 'pill-anchor' -Env $common
Start-Sleep 4; Hold $id 500; Probe 'anchored' $id; & $c signal $id up | Out-Null; Start-Sleep 2; & $c signal $id quit | Out-Null; Start-Sleep 2
'-- show_overlay off: activity is hidden, a failure is not'
$id = & "$PSScriptRoot\run.ps1" -Data nopill -Clip 03 -Tag 'pill-off' -Env $common
Start-Sleep 4; Hold $id 500; Probe 'hidden-recording' $id; & $c signal $id up | Out-Null; Start-Sleep -Milliseconds 900; Probe 'shown-failure' $id; Start-Sleep 3; & $c signal $id quit | Out-Null
Add-Type -AssemblyName System.Windows.Forms
'work areas: ' + (([Windows.Forms.Screen]::AllScreens | ForEach-Object { '{0} {1},{2} {3}x{4}{5}' -f $_.DeviceName, $_.WorkingArea.X, $_.WorkingArea.Y, $_.WorkingArea.Width, $_.WorkingArea.Height, $(if ($_.Primary) { ' primary' } else { '' }) }) -join '; ')

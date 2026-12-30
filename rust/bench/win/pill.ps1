# usage: pill.ps1   shows the pill in both states through event-driven dictations, and reads the window back: visibility, place, styles, and a capture of its own rectangle
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public struct RECT { public int L, T, R, B; }
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr](-4))
function Probe($name, $ownerPid) {
  $h = [W]::FindWindowW('CadentPill', [NullString]::Value); $r = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$r)
  $p = 0; [void][W]::GetWindowThreadProcessId($h, [ref]$p)
  $ex = [W]::GetWindowLongPtrW($h, -20).ToInt64()
  $fg = [W]::GetForegroundWindow()
  $line = '{0}: found={1} mine={2} visible={3} rect=({4},{5})-({6},{7}) layered={8} transparent={9} noactivate={10} topmost={11} toolwindow={12} has_focus={13}' -f $name, ($h -ne [IntPtr]::Zero), ($p -eq $ownerPid), [W]::IsWindowVisible($h), $r.L, $r.T, $r.R, $r.B, [bool]($ex -band 0x80000), [bool]($ex -band 0x20), [bool]($ex -band 0x8000000), [bool]($ex -band 0x8), [bool]($ex -band 0x80), ($fg -eq $h)
  if ([W]::IsWindowVisible($h) -and $r.R -gt $r.L) {
    $bmp = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size); $bmp.Save("$S\out\pill-$name.png"); $g.Dispose()
    $mid = $bmp.GetPixel([int]($bmp.Width / 2), [int]($bmp.Height / 2)); $edge = $bmp.GetPixel([int]($bmp.Width / 5), [int]($bmp.Height / 2)); $bmp.Dispose()
    $line += ' centre=#{0:x2}{1:x2}{2:x2} body=#{3:x2}{4:x2}{5:x2}' -f $mid.R, $mid.G, $mid.B, $edge.R, $edge.G, $edge.B
  }
  $line
}
$id = & "$PSScriptRoot\run.ps1" -Data cpu -Clip 06 -Tag 'pill' -Env @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'}
Start-Sleep 4
Probe 'idle' $id
& $c signal $id down | Out-Null; Start-Sleep -Milliseconds 600
Probe 'recording' $id
& $c signal $id up | Out-Null
Probe 'working' $id
Start-Sleep 2
Probe 'after' $id
& $c signal $id quit | Out-Null

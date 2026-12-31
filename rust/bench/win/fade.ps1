# usage: fade.ps1   shows that the pill fades in and out, by reading one screen pixel inside the pill's own rectangle while it comes and goes
# The pill is raised by an event (the chord while paused, which shows "Paused" for 1.5 s), on a scratch data directory. Nothing is typed,
# clicked or captured: one pixel is read about every 10 ms and only its brightness is kept.
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class P {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
  [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
  [DllImport("gdi32.dll")] public static extern uint GetPixel(IntPtr dc, int x, int y);
  public struct RECT { public int L, T, R, B; }
  public static int Luma(int x, int y) { var dc = GetDC(IntPtr.Zero); uint c = GetPixel(dc, x, y); ReleaseDC(IntPtr.Zero, dc); return (int)(((c & 255) * 299 + ((c >> 8) & 255) * 587 + ((c >> 16) & 255) * 114) / 1000); }
}
'@
[void][P]::SetProcessDpiAwarenessContext([IntPtr](-4))
function Pill($ownerPid) { $h = [IntPtr]::Zero; do { $h = [P]::FindWindowExW([IntPtr]::Zero, $h, 'CadentPill', [NullString]::Value); $p = 0; [void][P]::GetWindowThreadProcessId($h, [ref]$p) } while ($h -ne [IntPtr]::Zero -and $p -ne $ownerPid); $h }
$id = & "$PSScriptRoot\run.ps1" -Data cpu -Clip 06 -Tag 'fade' -Env @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'}
Start-Sleep 4
& $c signal $id pause | Out-Null; Start-Sleep -Milliseconds 300
& $c signal $id down | Out-Null; Start-Sleep -Milliseconds 500
$h = Pill $id; $r = New-Object P+RECT; [void][P]::GetWindowRect($h, [ref]$r)
$x = $r.L + [int](($r.B - $r.T) / 2); $y = $r.T + [int](($r.B - $r.T) / 5)
"pill at ($($r.L),$($r.T)) size $($r.R - $r.L)x$($r.B - $r.T); reading the pixel at ($x,$y)"
& $c signal $id up | Out-Null; Start-Sleep 3
$bare = [P]::Luma($x, $y); "brightness with no pill: $bare"
foreach ($run in 1..3) {
  $watch = [Diagnostics.Stopwatch]::StartNew(); & $c signal $id down | Out-Null
  $seen = New-Object Collections.Generic.List[object]
  while ($watch.ElapsedMilliseconds -lt 2400) { $seen.Add(@($watch.ElapsedMilliseconds, [P]::Luma($x, $y))); Start-Sleep -Milliseconds 5 }
  & $c signal $id up | Out-Null
  $full = ($seen | ForEach-Object { $_[1] } | Group-Object | Sort-Object Count -Descending | Where-Object { [int]$_.Name -ne $bare } | Select-Object -First 1).Name -as [int]
  $firstChange = ($seen | Where-Object { $_[1] -ne $bare } | Select-Object -First 1)[0]
  $firstFull = ($seen | Where-Object { $_[1] -eq $full } | Select-Object -First 1)[0]
  $lastFull = ($seen | Where-Object { $_[1] -eq $full } | Select-Object -Last 1)[0]
  $backBare = ($seen | Where-Object { $_[0] -gt $lastFull -and $_[1] -eq $bare } | Select-Object -First 1)[0]
  $inSteps = @($seen | Where-Object { $_[0] -ge $firstChange -and $_[0] -lt $firstFull } | ForEach-Object { $_[1] } | Select-Object -Unique)
  $outSteps = @($seen | Where-Object { $_[0] -gt $lastFull -and $_[0] -lt $backBare } | ForEach-Object { $_[1] } | Select-Object -Unique)
  "run $run`: full brightness $full; coming in took $($firstFull - $firstChange) ms through [$($inSteps -join ' ')]; shown $($lastFull - $firstFull) ms; going took $($backBare - $lastFull) ms through [$($outSteps -join ' ')]; $($seen.Count) readings"
  Start-Sleep -Milliseconds 800
}
& $c signal $id pause | Out-Null; Start-Sleep -Milliseconds 300
& $c signal $id quit | Out-Null; Start-Sleep 2
'left running: ' + @(Get-Process cadent, cadent-speech -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*scratch*' }).Count

# usage: bar2.ps1 -Data auto|cpu   hotkey release to text: 8 event-driven dictations per clip, the first dropped, median of 7
param([string]$Data = 'auto', [int]$Runs = 8, [int]$HoldMs = 250, [string]$Exe = 'cadent')
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
foreach ($clip in '03', 'jfk', '06') {
  $id = & "$PSScriptRoot\run.ps1" -Data $Data -Exe $Exe -Clip $clip -Tag "bar2-$Data-$clip" -Env @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_IDLE_UNLOAD_S = '3600'}
  Start-Sleep 5
  for ($i = 0; $i -lt $Runs; $i++) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds $HoldMs; & $c signal $id up | Out-Null; Start-Sleep -Milliseconds 2500 }
  & $c signal $id quit | Out-Null; Start-Sleep 2
  $log = Get-Content "$S\out\bar2-$Data-$clip.log"
  $ms = @($log | Select-String 'release_to_text_ms=(\d+)' | ForEach-Object { [int]$_.Matches[0].Groups[1].Value }) | Select-Object -Skip 1
  $sorted = @($ms | Sort-Object)
  $landed = ($log | Select-String 'speech: .* on (\S+) ').Matches[0].Groups[1].Value
  '{0} clip={1} landed={2} n={3} median={4} min={5} max={6} ms  all={7}' -f $Data, $clip, $landed, $sorted.Count, $sorted[[int](($sorted.Count - 1) / 2)], $sorted[0], $sorted[-1], ($ms -join ',')
}

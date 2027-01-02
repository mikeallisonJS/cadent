# usage: bar3.ps1   launch to ready (first run under a new worker name, then later runs), and memory loaded, after 20 dictations, and after the idle unload
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $T = "$S\target\release"; $c = "$T\cadent.exe"
function Ready($id, $tag) {
  $start = [DateTimeOffset](Get-Process -Id $id).StartTime
  $line = Get-Content "$S\out\$tag.log" | Select-String 'speech: .* ready in' | Select-Object -First 1
  $ts = [double]($line.Line -split ' ')[0]
  '{0}: launch to ready {1:N2} s; {2}' -f $tag, ($ts - $start.ToUnixTimeMilliseconds() / 1000), ($line.Line -replace '^.*speech: \S+ on ', '')
}
$stamp = Get-Date -Format 'HHmmss'
foreach ($n in 1, 2) {
  $worker = "$S\out\cadent-speech-first-$stamp-$n.exe"; Copy-Item "$T\cadent-speech.exe" $worker
  $id = & "$PSScriptRoot\run.ps1" -Data auto -Tag "first-$n" -Env @{CADENT_SPEECH_WORKER = $worker; CADENT_ONLY_APP = '__none__'}
  Start-Sleep 25; Ready $id "first-$n"; & $c signal $id quit | Out-Null; Start-Sleep 2; Remove-Item $worker
}
foreach ($data in 'auto', 'cpu') {
  foreach ($n in 1, 2, 3) {
    $id = & "$PSScriptRoot\run.ps1" -Data $data -Tag "later-$data-$n" -Env @{CADENT_ONLY_APP = '__none__'}
    Start-Sleep 5; Ready $id "later-$data-$n"; & $c signal $id quit | Out-Null; Start-Sleep 2
  }
  $id = & "$PSScriptRoot\run.ps1" -Data $data -Clip jfk -Tag "mem-$data" -Env @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_IDLE_UNLOAD_S = '20'}
  Start-Sleep 5; "-- $data, just loaded"; & "$PSScriptRoot\mem.ps1" -ProcessId $id
  for ($i = 0; $i -lt 20; $i++) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 250; & $c signal $id up | Out-Null; Start-Sleep -Milliseconds 1500 }
  "-- $data, after 20 dictations"; & "$PSScriptRoot\mem.ps1" -ProcessId $id
  Start-Sleep 30; "-- $data, after the idle unload"; & "$PSScriptRoot\mem.ps1" -ProcessId $id
  & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 250; & $c signal $id up | Out-Null; Start-Sleep 3
  & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 2000; & $c signal $id up | Out-Null; Start-Sleep 3
  "-- $data, the dictation after the unload (0.25 s hold), then one more (2 s hold)"
  Get-Content "$S\out\mem-$data.log" | Select-String 'dictation' | Select-Object -Last 2 | ForEach-Object { '   ' + ($_.Line -replace '^\S+ INFO ', '' -replace ' inject_ms.*', '') }
  & $c signal $id quit | Out-Null; Start-Sleep 2
}

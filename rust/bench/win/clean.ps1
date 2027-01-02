# usage: clean.ps1 -Data clean|clean-cpu   cleanup through the worker: load time, release to cleaned text for 15 transcripts of three lengths, memory with both workers loaded and after cleanup is switched off
param([string]$Data = 'clean')
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"; $tag = "clean-$Data"
$texts = (Get-Content "$PSScriptRoot\texts.txt" | Where-Object { $_.Trim() }) -join '|'
$envs = @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_LOG_TEXT = '1'; CADENT_LLAMA_SERVER = "$S\llama-server\llama-server.exe"; CADENT_TEST_TEXT = $texts; CADENT_IDLE_UNLOAD_S = '3600'}
function Ready($tag, $count) { $n = 0; while (@(Get-Content "$S\out\$tag.log" -ErrorAction SilentlyContinue | Select-String 'cleanup: ready').Count -lt $count -and $n -lt 600) { Start-Sleep -Milliseconds 200; $n++ } }
$cfgPath = "$S\data-$Data\config.json"; $cfg = Get-Content $cfgPath -Raw | ConvertFrom-Json; $cfg | Add-Member -Force cleanup_mode $true; $cfg | Add-Member -Force paused $false; $cfg | ConvertTo-Json -Depth 5 | Set-Content $cfgPath
$id = & "$PSScriptRoot\run.ps1" -Data $Data -Clip 03 -Tag $tag -Env $envs
Ready $tag 1; Start-Sleep 1
'-- both workers loaded'; & "$PSScriptRoot\mem.ps1" -ProcessId $id
for ($i = 0; $i -lt 16; $i++) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 300; & $c signal $id up | Out-Null; Start-Sleep -Milliseconds $(if ($Data -like '*cpu*') { 9000 } else { 1800 }) }
'-- after 16 dictations'; & "$PSScriptRoot\mem.ps1" -ProcessId $id
& $c signal $id cleanup | Out-Null; Start-Sleep 2
'-- cleanup switched off'; & "$PSScriptRoot\mem.ps1" -ProcessId $id
& $c signal $id cleanup | Out-Null; Ready $tag 2; Start-Sleep 1
& $c signal $id down | Out-Null; Start-Sleep -Milliseconds 300; & $c signal $id up | Out-Null; Start-Sleep -Milliseconds $(if ($Data -like '*cpu*') { 6000 } else { 3000 })
& $c signal $id pause | Out-Null; Start-Sleep 2
'-- paused (cleanup still on in config.json)'; & "$PSScriptRoot\mem.ps1" -ProcessId $id
& $c signal $id pause | Out-Null; Start-Sleep 1
& $c signal $id quit | Out-Null; Start-Sleep 3
$log = Get-Content "$S\out\$tag.log"
$log | Select-String 'cleanup: ' | ForEach-Object { '   ' + ($_.Line -replace '^\S+ ', '') }
$rows = @($log | Select-String 'dictation: audio.*engine_ms=(\d+) cleanup_ms=(\d+) release_to_text_ms=(\d+).*chars=(\d+)' | ForEach-Object { [pscustomobject]@{speech = [int]$_.Matches[0].Groups[1].Value; clean = [int]$_.Matches[0].Groups[2].Value; total = [int]$_.Matches[0].Groups[3].Value; chars = [int]$_.Matches[0].Groups[4].Value } })
"   first dictation after the load: cleanup $($rows[0].clean) ms, release to text $($rows[0].total) ms"
"   first dictation after the reload: cleanup $($rows[16].clean) ms, release to text $($rows[16].total) ms"
$names = 'short', 'medium', 'long'
for ($k = 0; $k -lt 3; $k++) {
  $set = @($rows[1..15] | Where-Object { [Math]::Floor(($rows.IndexOf($_) % 15) / 5) -eq $k })
  $cl = @($set.clean | Sort-Object); $to = @($set.total | Sort-Object)
  '   {0}: cleanup median {1} ms ({2} to {3}); release to cleaned text median {4} ms' -f $names[$k], $cl[2], $cl[0], $cl[4], $to[2]
}
$outs = @($log | Select-String 'dictation: text="(.*)"$' | ForEach-Object { $_.Matches[0].Groups[1].Value })
$outs | Set-Content "$S\out\$tag-texts.txt"
"   e.g. $($outs[1]) | $($outs[6].Substring(0, [Math]::Min(110, $outs[6].Length)))"
"   left running: $((Get-Process llama-server, cadent, cadent-speech -ErrorAction SilentlyContinue | Measure-Object).Count)"

# usage: bar1.ps1 [-Exe cadent|cadent-speech]   idle memory and CPU with the worker unloaded, before and after a dictation from the real microphone
param([string]$Exe = 'cadent', [string]$Data = 'auto')
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
$id = & "$PSScriptRoot\run.ps1" -Data $Data -Exe $Exe -Tag "bar1-$Exe" -Env @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_IDLE_UNLOAD_S = '15'}
"== $Exe pid $id"; Start-Sleep 8
'-- model loaded, before any dictation'; & "$PSScriptRoot\mem.ps1" -ProcessId $id
Start-Sleep 22
'-- worker unloaded, before any dictation'; & "$PSScriptRoot\mem.ps1" -ProcessId $id -Samples 13 -Interval 10
& $c signal $id down | Out-Null; Start-Sleep -Milliseconds 1500; & $c signal $id up | Out-Null; Start-Sleep 3
'-- model loaded, after a dictation from the real microphone'; & "$PSScriptRoot\mem.ps1" -ProcessId $id
Start-Sleep 25
'-- worker unloaded, after a dictation from the real microphone'; & "$PSScriptRoot\mem.ps1" -ProcessId $id -Samples 13 -Interval 10
& $c signal $id quit | Out-Null; Start-Sleep 2
Get-Content "$S\out\bar1-$Exe.log" | ForEach-Object { $_ -replace ' app=.*', '' }

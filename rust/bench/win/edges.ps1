# usage: edges.ps1   three things the resident process says that need a clock or an unready model to see, each on a scratch data directory:
# the chord before setup is finished, the chord while the speech model is still loading, and a recording that reaches max_utterance_seconds.
# The chord is raised as an event. Notifications are kept off the screen (CADENT_NO_TOASTS) and read from the log.
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
function Fresh($name, $config) { $dir = "$S\data-$name"; if ($dir -notlike '*scratch*') { throw 'not scratch' }
  if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }; New-Item -ItemType Directory $dir | Out-Null
  if ($config) { $config | ConvertTo-Json | Set-Content "$dir\config.json" -Encoding UTF8 } }
function Said($name, $pattern) { $log = "$S\data-$name\cadent-rs.log"; if (Test-Path $log) { @(Select-String -Path $log -Pattern $pattern | ForEach-Object { $_.Line -replace '^\S+\s+', '' }) } else { @() } }
$model = (Get-Content "$S\data-cpu\config.json" | ConvertFrom-Json).stt_model
$quiet = @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_UI_NO_ACTIVATE = '1'; CADENT_UI_NO_MIC = '1'; CADENT_UI_AT = '60,60'}

'== the chord before setup is finished (an empty data directory)'
Fresh 'edge-setup' $null
$id = & "$PSScriptRoot\run.ps1" -Data edge-setup -Clip 06 -Tag 'edge-setup' -Env $quiet
Start-Sleep 3; & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 400; & $c signal $id up | Out-Null; Start-Sleep 1
Said 'edge-setup' 'notice' | ForEach-Object { "  $_" }; '  dictations recorded: ' + @(Said 'edge-setup' ' dictation: ').Count
& $c signal $id quit | Out-Null; Start-Sleep 2

'== the chord while the speech model is still loading'
Fresh 'edge-loading' @{ hotkey_mode = 'hold'; stt_model = $model; stt_device = 'cpu'; injection_method = 'type'; setup_complete = $true }
$id = & "$PSScriptRoot\run.ps1" -Data edge-loading -Clip 06 -Tag 'edge-loading' -Env $quiet
$tries = 0; do { & $c signal $id down 2>$null | Out-Null; $ok = $LASTEXITCODE -eq 0; $tries++ } while (-not $ok -and $tries -lt 200)
Start-Sleep -Milliseconds 260; & $c signal $id up | Out-Null; Start-Sleep 4
Said 'edge-loading' 'notice|speech: .* on ' | ForEach-Object { "  $_" }
& $c signal $id quit | Out-Null; Start-Sleep 2

'== a recording that reaches max_utterance_seconds (set to 2)'
Fresh 'edge-max' @{ hotkey_mode = 'hold'; stt_model = $model; stt_device = 'cpu'; injection_method = 'type'; setup_complete = $true; max_utterance_seconds = 2 }
$id = & "$PSScriptRoot\run.ps1" -Data edge-max -Clip 06 -Tag 'edge-max' -Env $quiet
Start-Sleep 5; $watch = [Diagnostics.Stopwatch]::StartNew(); & $c signal $id down | Out-Null
while ($watch.ElapsedMilliseconds -lt 6000 -and -not (Said 'edge-max' 'Stopped at')) { Start-Sleep -Milliseconds 50 }
"  the notice was in the log $($watch.ElapsedMilliseconds) ms after the chord went down, with the chord still held"
Start-Sleep 2; Said 'edge-max' 'notice|dictation' | ForEach-Object { "  $_" }
& $c signal $id up | Out-Null; Start-Sleep 1; & $c signal $id quit | Out-Null; Start-Sleep 2
'left running: ' + @(Get-Process cadent, cadent-speech, cadent-settings -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*scratch*' }).Count

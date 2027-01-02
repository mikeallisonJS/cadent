# usage: guard.ps1 [-Model <cleanup .gguf>] [-Runs 5]   the clip the Linux thread found cleanup shortening: jfk.wav through cleanup on the
# processor with the smallest cleanup model, on a scratch data directory. Prints what was inserted each run: first with the floor as it ships, then after the settings window lowers it to today's 40%, without a restart.
param([string]$Model = '', [int]$Runs = 5)
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
if (-not $Model) { $Model = "$S\models\llm\Llama-3.2-1B-Instruct-Q4_K_M.gguf" }
$dir = "$S\data-guard"; if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }; New-Item -ItemType Directory $dir | Out-Null
$speech = (Get-Content "$S\data-cpu\config.json" | ConvertFrom-Json).stt_model
@{ hotkey_mode = 'hold'; stt_model = $speech; stt_device = 'cpu'; llm_model_path = $Model; llm_runtime = 'cpu'; cleanup_mode = $true; setup_complete = $true; injection_method = 'type' } |
  ConvertTo-Json | Set-Content "$dir\config.json" -Encoding utf8NoBOM
$id = & "$PSScriptRoot\run.ps1" -Data guard -Clip jfk -Tag guard -Env @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_LOG_TEXT = '1'; CADENT_LLAMA_SERVER = "$S\llama-server\llama-server.exe"; CADENT_IDLE_UNLOAD_S = '3600'
  CADENT_SETTINGS = "$S\target\release\cadent-settings.exe"; CADENT_UI_DO = 'nav,2,;cleanup_min_kept,40,'; CADENT_UI_NO_ACTIVATE = '1'; CADENT_UI_NO_MIC = '1'; CADENT_UI_AT = '60,60'; CADENT_UI_QUIT_AFTER = '4'}
function Dictate($times) { for ($i = 0; $i -lt $times; $i++) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 300; & $c signal $id up | Out-Null; Start-Sleep 8 } }
function Said($from) { @(Get-Content "$dir\cadent-rs.log" | Select-Object -Skip $from | Select-String 'set aside|dictation: text' | ForEach-Object { '  ' + ($_.Line -replace '^\S+\s+', '') }) }
$n = 0; while (-not ((Test-Path "$dir\cadent-rs.log") -and (Select-String -Path "$dir\cadent-rs.log" -Pattern "cleanup: ready" -Quiet)) -and $n -lt 300) { Start-Sleep -Milliseconds 200; $n++ }
"== with the floor as it ships ($((Get-Content "$dir\config.json" -Raw | ConvertFrom-Json).cleanup_min_kept ?? 'not in config.json: the default'))"
Dictate $Runs; Said 0
# The settings window, opened by the running app, sets "Cleanup must keep at least" to 40% and closes. Nothing is restarted.
$mark = @(Get-Content "$dir\cadent-rs.log").Count; $started = (Get-Process -Id $id).StartTime
& $c signal $id settings | Out-Null; Start-Sleep 7
"== after the settings window set it to $((Get-Content "$dir\config.json" -Raw | ConvertFrom-Json).cleanup_min_kept), in the same run (process started $($started.ToString('HH:mm:ss')), still pid $id)"
Dictate 2; Said $mark
& $c signal $id quit | Out-Null; Start-Sleep 3
'left running: ' + @(Get-Process cadent, cadent-speech, llama-server -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*scratch*' }).Count

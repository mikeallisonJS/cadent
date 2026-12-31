# usage: guard.ps1 [-Model <cleanup .gguf>] [-Runs 5]   the clip the Linux thread found cleanup shortening: jfk.wav through cleanup on the
# processor with the smallest cleanup model, on a scratch data directory. Prints what was heard and what cleanup made of it, each run.
param([string]$Model = '', [int]$Runs = 5)
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
if (-not $Model) { $Model = "$S\models\llm\Llama-3.2-1B-Instruct-Q4_K_M.gguf" }
$dir = "$S\data-guard"; if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }; New-Item -ItemType Directory $dir | Out-Null
$speech = (Get-Content "$S\data-cpu\config.json" | ConvertFrom-Json).stt_model
@{ hotkey_mode = 'hold'; stt_model = $speech; stt_device = 'cpu'; llm_model_path = $Model; llm_runtime = 'cpu'; cleanup_mode = $true; setup_complete = $true; injection_method = 'type' } |
  ConvertTo-Json | Set-Content "$dir\config.json" -Encoding utf8NoBOM
$id = & "$PSScriptRoot\run.ps1" -Data guard -Clip jfk -Tag guard -Env @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_LOG_TEXT = '1'; CADENT_LLAMA_SERVER = "$S\llama-server\llama-server.exe"; CADENT_IDLE_UNLOAD_S = '3600'}
$n = 0; while (-not (Select-String -Path "$dir\cadent-rs.log" -Pattern 'cleanup: ready' -Quiet -ErrorAction SilentlyContinue) -and $n -lt 300) { Start-Sleep -Milliseconds 200; $n++ }
for ($i = 0; $i -lt $Runs; $i++) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 300; & $c signal $id up | Out-Null; Start-Sleep 8 }
& $c signal $id quit | Out-Null; Start-Sleep 3
Get-Content "$dir\cadent-rs.log" | Select-String 'cleanup|dictation|text|raw' | ForEach-Object { $_.Line -replace '^\S+\s+', '' }
'left running: ' + @(Get-Process cadent, cadent-speech, llama-server -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*scratch*' }).Count

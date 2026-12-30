# usage: resume.ps1   a speech-model download stopped part way from the tray's command, then resumed by the next start
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
function Lines($tag, $match) { Get-Content "$S\out\$tag.log" | Select-String $match | ForEach-Object { '   ' + ($_.Line -replace '^\S+ ', '') } }
$common = @{CADENT_TEST_SIGNALS = '1'; CADENT_LOG_TEXT = '1'; CADENT_ONLY_APP = '__none__'}
New-Item -ItemType Directory -Force "$S\data-dl2" | Out-Null
Set-Content "$S\data-dl2\config.json" '{"hotkey": "<ctrl>+<cmd>", "hotkey_mode": "hold", "stt_device": "cpu", "stt_model": "parakeet-tdt-0.6b-v2"}'
Remove-Item "$S\data-dl2\models" -Recurse -ErrorAction SilentlyContinue
$file = "$S\data-dl2\models\transcribe-cpp\parakeet-tdt-0.6b-v2-Q4_K_M.gguf"; $part = "$file.part"
function Size($p) { try { (Get-Item $p -ErrorAction Stop).Length } catch { 0 } }
$id = & "$PSScriptRoot\run.ps1" -Data dl2 -Clip 03 -Tag 'resume-1'
$n = 0; while ((Size $part) -lt 120MB -and -not (Test-Path $file) -and $n -lt 600) { Start-Sleep -Milliseconds 100; $n++ }
& $c signal $id cancel-download | Out-Null; Start-Sleep 2
$kept = Size $part
"   stopped with $([math]::Round($kept / 1MB)) MiB kept; whole file present: $(Test-Path $file); downloader still running: $([bool](Get-Process cadent-speech -ErrorAction SilentlyContinue))"
& $c signal $id quit | Out-Null; Start-Sleep 2; Lines 'resume-1' 'download|notice'
$id = & "$PSScriptRoot\run.ps1" -Data dl2 -Clip 03 -Tag 'resume-2' -Env $common
$n = 0; while (-not (Test-Path $file) -and $n -lt 600) { Start-Sleep -Milliseconds 200; $n++ }
Start-Sleep 4; & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 300; & $c signal $id up | Out-Null; Start-Sleep 3; & $c signal $id quit | Out-Null; Start-Sleep 2
"   sha256 $((Get-FileHash $file -Algorithm SHA256).Hash.ToLower()); .part left: $(Test-Path $part)"
Lines 'resume-2' 'download|speech: |text=|WARN'

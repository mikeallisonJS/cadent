# usage: arrive.ps1   the first start bringing settings, words and history across from a made-up Cadent folder, end to end, in scratch
# The folder to bring from is made by today's storage code (bench/todays_folder.py), never today's real folder: the app is started on a scratch
# data directory, where it looks for nothing of today's unless CADENT_BRING_OVER_FROM names a folder. Notifications are kept off the screen and
# read from the log. Models are put in place beforehand so that nothing is downloaded.
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
$repo = (Resolve-Path "$PSScriptRoot\..\..\..").Path
function Fresh($dir) { if ($dir -notlike '*scratch*') { throw 'not scratch' }; if (Test-Path $dir) { Remove-Item -Recurse -Force $dir } }
function Hashed($dir) { (Get-ChildItem $dir -Recurse -File | Sort-Object FullName | ForEach-Object { "$($_.FullName.Substring($dir.Length)) $((Get-FileHash $_.FullName).Hash)" }) -join "`n" }
function Log($data, $pattern) { if (-not (Test-Path "$S\data-$data\cadent-rs.log")) { return @() }; @(Select-String -Path "$S\data-$data\cadent-rs.log" -Pattern $pattern -ErrorAction SilentlyContinue | ForEach-Object { $_.Line -replace '^\S+\s+', '' }) }
$quiet = @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_LOG_TEXT = '1'; CADENT_UI_NO_ACTIVATE = '1'; CADENT_UI_NO_MIC = '1'; CADENT_UI_AT = '60,60'
  CADENT_LLAMA_SERVER = "$S\llama-server\llama-server.exe"; CADENT_IDLE_UNLOAD_S = '3600' }
$old = "$S\todays-folder-arrive"; Fresh $old
Push-Location $repo; uv run --frozen python rust\bench\todays_folder.py $old | Out-Null; Pop-Location
$before = Hashed $old
'== a first start, with a folder of Cadent''s to bring from'
Fresh "$S\data-arrive"; New-Item -ItemType Directory "$S\data-arrive\models\transcribe-cpp", "$S\data-arrive\models\llm" -Force | Out-Null
Copy-Item "$S\data-novk\models\transcribe-cpp\parakeet-tdt-0.6b-v2-Q4_K_M.gguf" "$S\data-arrive\models\transcribe-cpp"
Copy-Item "$S\models\llm\Qwen3-1.7B-Q4_K_M.gguf" "$S\data-arrive\models\llm"
$id = & "$PSScriptRoot\run.ps1" -Data arrive -Clip 03 -Tag arrive-1 -Env ($quiet + @{CADENT_BRING_OVER_FROM = $old})
$n = 0; while (-not (Log arrive 'cleanup: ready') -and $n -lt 150) { Start-Sleep -Milliseconds 200; $n++ }
& $c signal $id down | Out-Null; Start-Sleep -Milliseconds 400; & $c signal $id up | Out-Null; Start-Sleep 5
Log arrive 'first start|notice|window: |speech: .* on |cleanup: ready|dictation: ' | ForEach-Object { "  $($_.Substring(0, [Math]::Min(330, $_.Length)))" }
& $c signal $id quit | Out-Null; Start-Sleep 3
'  files here now: ' + ((Get-ChildItem "$S\data-arrive" -File | ForEach-Object Name) -join ', ')
$cfg = Get-Content "$S\data-arrive\config.json" -Raw | ConvertFrom-Json
"  hotkey=$($cfg.hotkey) stt_model=$($cfg.stt_model) stt_engine=$($cfg.stt_engine) cleanup_mode=$($cfg.cleanup_mode) setup_complete=$($cfg.setup_complete) autostart=$($cfg.autostart) paused=$($cfg.paused) overrides=$(@($cfg.app_overrides).Count)"
"  llm_model_path=$($cfg.llm_model_path)"
'  the marker: ' + ((Get-Content "$S\data-arrive\brought-over.json" -Raw | ConvertFrom-Json | Select-Object when, brought, rolled_back | ConvertTo-Json -Compress))
'== a second start of the same folder, with one setting changed by hand in between'
$cfg | Add-Member -Force hotkey '<ctrl>+<alt>+f8'; $cfg | ConvertTo-Json -Depth 6 | Set-Content "$S\data-arrive\config.json" -Encoding utf8NoBOM
$id = & "$PSScriptRoot\run.ps1" -Data arrive -Clip 03 -Tag arrive-2 -Env ($quiet + @{CADENT_BRING_OVER_FROM = $old})
Start-Sleep 5; & $c signal $id quit | Out-Null; Start-Sleep 3
"  'first start' lines in its log: $(@(Log arrive 'first start').Count); hotkey afterwards: $((Get-Content "$S\data-arrive\config.json" -Raw | ConvertFrom-Json).hotkey)"
'== a first start on an empty scratch folder with no folder named to bring from'
Fresh "$S\data-arrive-none"; New-Item -ItemType Directory "$S\data-arrive-none" | Out-Null
$id = & "$PSScriptRoot\run.ps1" -Data arrive-none -Clip 03 -Tag arrive-3 -Env $quiet
Start-Sleep 5; & $c signal $id quit | Out-Null; Start-Sleep 3
"  'first start' lines: $(@(Log arrive-none 'first start').Count); marker written: $(Test-Path "$S\data-arrive-none\brought-over.json"); $((Log arrive-none 'window: ') -join '; ')"
"== Cadent's folder afterwards: $(if ((Hashed $old) -eq $before) { 'every file hashes as before' } else { 'CHANGED' }) ($(@(Get-ChildItem $old -Recurse -File).Count) files)"
'left running: ' + @(Get-Process cadent, cadent-speech, cadent-settings, llama-server -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*scratch*' }).Count

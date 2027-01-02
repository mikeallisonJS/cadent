# usage: mic.ps1   what becomes of the microphone on Windows, each case on a scratch data directory
# 1 and 2: a made-up Cadent folder whose chosen microphone is one of today's names for a real device here (the name the old MME list cuts to 31
#    characters, then a kernel-streaming name), brought across at a first start; one short real recording shows which device was opened.
# 3: a first start whose chosen microphone Windows knows and is not connected: kept, and said once; then a later start. 4: a microphone Windows refuses (a test switch stands in). 5: a microphone that gives only silence
#    (a clip of zeros stands in). Today's app is not started, its real folder is not read, and no privacy setting is changed.
# Cases 1 to 3 open the real microphone for under a second each; nothing is inserted and the scratch folders are deleted at the end.
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
$repo = (Resolve-Path "$PSScriptRoot\..\..\..").Path
function Fresh($dir) { if ($dir -notlike '*scratch*') { throw 'not scratch' }; if (Test-Path $dir) { Remove-Item -Recurse -Force $dir } }
function Log($data, $pattern) { if (-not (Test-Path "$S\data-$data\cadent-rs.log")) { return @() }; @(Select-String -Path "$S\data-$data\cadent-rs.log" -Pattern $pattern | ForEach-Object { ($_.Line -replace '^\S+\s+', '') }) }
function Show($data, $pattern) { Log $data $pattern | ForEach-Object { "  $($_.Substring(0, [Math]::Min(300, $_.Length)))" } }
function Dictate($id, $ms) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds $ms; & $c signal $id up | Out-Null; Start-Sleep 3 }
$speech = "$S\data-novk\models\transcribe-cpp\parakeet-tdt-0.6b-v2-Q4_K_M.gguf"
$quiet = @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_UI_NO_ACTIVATE = '1'; CADENT_UI_NO_MIC = '1'; CADENT_UI_AT = '60,60'; CADENT_IDLE_UNLOAD_S = '3600'}
function Ready($data) { $n = 0; while (-not (Log $data 'speech: .* on ') -and $n -lt 100) { Start-Sleep -Milliseconds 200; $n++ } }

$here = @(& $c input-devices | ForEach-Object { "$_" } | Where-Object { $_ }); if (-not $here.Count) { throw 'this build does not list its microphones' }
Push-Location $repo; $todays = @(uv run --frozen python rust\bench\todays_microphones.py | ForEach-Object { $_ | ConvertFrom-Json }); Pop-Location
"this app lists $($here.Count) microphones; today's app lists $($todays.Count) names for them, from $(@($todays.api | Select-Object -Unique).Count) host APIs"
$cut = $todays | Where-Object { $_.api -eq 'MME' -and $_.name.Length -eq 31 } |
  Where-Object { $n = $_.name; ($here -notcontains $n) -and @($here | Where-Object { $_.StartsWith($n) }).Count -eq 1 } | Select-Object -First 1
$driver = $todays | Where-Object { $_.api -eq 'Windows WDM-KS' -and $_.name -like 'Microphone (*' -and $here -notcontains $_.name } | Select-Object -First 1
if (-not $cut -or -not $driver) { throw "no name of each kind to try: cut short '$($cut.name)', kernel streaming '$($driver.name)'" }
"this app's name for the device whose MME name is cut short: '$($here | Where-Object { $_.StartsWith($cut.name) })'"
$n = 0
foreach ($case in @(@('a name the MME list cut short', $cut.name), @('a kernel-streaming name', $driver.name))) {
  $n++; "== $n. a first start: Cadent's folder has $($case[0]): '$($case[1])' ($($case[1].Length) characters)"
  $old = "$S\todays-folder-mic"; Fresh $old; Push-Location $repo; uv run --frozen python rust\bench\todays_folder.py $old $case[1] | Out-Null; Pop-Location
  "  stored by today's code: '$((Get-Content "$old\config.json" -Raw | ConvertFrom-Json).input_device)'"
  Fresh "$S\data-mic"; New-Item -ItemType Directory "$S\data-mic\models\transcribe-cpp", "$S\data-mic\models\llm" -Force | Out-Null
  Copy-Item $speech "$S\data-mic\models\transcribe-cpp"; Copy-Item "$S\models\llm\Qwen3-1.7B-Q4_K_M.gguf" "$S\data-mic\models\llm"
  $id = & "$PSScriptRoot\run.ps1" -Data mic -Tag "mic-$n" -Env ($quiet + @{CADENT_BRING_OVER_FROM = $old; CADENT_LLAMA_SERVER = "$S\llama-server\llama-server.exe"})
  Ready mic; Dictate $id 500
  Show mic 'first start|audio: |microphone'
  "  in this app's config.json now: input_device = $((Get-Content "$S\data-mic\config.json" -Raw | ConvertFrom-Json).input_device | ConvertTo-Json)"
  & $c signal $id quit | Out-Null; Start-Sleep 3
}
function Plain($more) { Fresh "$S\data-mic"; New-Item -ItemType Directory "$S\data-mic" | Out-Null
  (@{ hotkey_mode = 'hold'; stt_model = $speech; stt_device = 'cpu'; setup_complete = $true; injection_method = 'type' } + $more) | ConvertTo-Json | Set-Content "$S\data-mic\config.json" -Encoding utf8NoBOM }
$known = @(& $c known-input-devices | ForEach-Object { "$_" } | Where-Object { $_ })
$away = $known | Where-Object { $here -notcontains $_ -and $_ -like 'Headset (*' } | Select-Object -First 1
if (-not $away) { $away = $known | Where-Object { $here -notcontains $_ } | Select-Object -First 1 }
"== 3. a first start: Cadent's folder has a microphone Windows knows and that is not connected: '$away' (Windows knows $($known.Count), $($here.Count) are connected)"
$old = "$S\todays-folder-mic"; Fresh $old; Push-Location $repo; uv run --frozen python rust\bench\todays_folder.py $old $away | Out-Null; Pop-Location
Fresh "$S\data-mic"; New-Item -ItemType Directory "$S\data-mic\models\transcribe-cpp", "$S\data-mic\models\llm" -Force | Out-Null
Copy-Item $speech "$S\data-mic\models\transcribe-cpp"; Copy-Item "$S\models\llm\Qwen3-1.7B-Q4_K_M.gguf" "$S\data-mic\models\llm"
$id = & "$PSScriptRoot\run.ps1" -Data mic -Tag mic-3 -Env ($quiet + @{CADENT_BRING_OVER_FROM = $old; CADENT_LLAMA_SERVER = "$S\llama-server\llama-server.exe"})
Ready mic; Dictate $id 500; Dictate $id 500
Show mic 'first start|audio: |notice \(.*(microphone|came with you)'
"  in this app's config.json now: input_device = $((Get-Content "$S\data-mic\config.json" -Raw | ConvertFrom-Json).input_device | ConvertTo-Json)"
"  notices that name the microphone: $(@(Log mic 'notice ' | Where-Object { $_ -like "*$away*" }).Count)"
& $c signal $id quit | Out-Null; Start-Sleep 3
'== 3b. a later start of the same folder, the microphone still not connected, two dictations'
$id = & "$PSScriptRoot\run.ps1" -Data mic -Tag mic-3b -Env $quiet; Ready mic; Dictate $id 500; Dictate $id 500
Show mic 'audio: recording|notice \(.*microphone'; & $c signal $id quit | Out-Null; Start-Sleep 3
'== 4. a microphone Windows will not open (CADENT_TEST_MIC_WILL_NOT_OPEN stands in for the refusal)'
Plain @{}
$id = & "$PSScriptRoot\run.ps1" -Data mic -Clip 03 -Tag mic-4 -Env ($quiet + @{CADENT_TEST_MIC_WILL_NOT_OPEN = 'Access is denied. (0x80070005)'}); Ready mic; Dictate $id 500
Show mic 'notice|dictation: '; "  dictations in History: $(@(Log mic ' dictation: ').Count)"; & $c signal $id quit | Out-Null; Start-Sleep 3
'== 5. a microphone that gives only silence (a clip of zeros stands in)'
$silence = "$S\clips\silence.wav"; $bytes = New-Object byte[] (44 + 64000); $w = New-Object IO.BinaryWriter ([IO.MemoryStream]::new($bytes))
$w.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $w.Write([int](36 + 64000)); $w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $w.Write([int]16); $w.Write([int16]1); $w.Write([int16]1)
$w.Write([int]16000); $w.Write([int]32000); $w.Write([int16]2); $w.Write([int16]16); $w.Write([Text.Encoding]::ASCII.GetBytes('data')); $w.Write([int]64000); $w.Dispose(); [IO.File]::WriteAllBytes($silence, $bytes)
Plain @{}
$id = & "$PSScriptRoot\run.ps1" -Data mic -Clip silence -Tag mic-5 -Env $quiet; Ready mic; Dictate $id 500
Show mic 'audio: |notice'; & $c signal $id quit | Out-Null; Start-Sleep 3
Fresh "$S\data-mic"; Fresh "$S\todays-folder-mic"
'left running: ' + @(Get-Process cadent, cadent-speech, cadent-settings -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*scratch*' }).Count

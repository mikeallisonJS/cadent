# usage: behave2.ps1   what the windowless app does beyond the loop, driven through events with no input sent: vocabulary and snippets, a learned rule, run at login, the slow-CPU row, and a download that is stopped and resumed
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
function Dictate($id) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 300; & $c signal $id up | Out-Null; Start-Sleep 3 }
function Lines($tag, $match) { Get-Content "$S\out\$tag.log" | Select-String $match | ForEach-Object { '   ' + ($_.Line -replace '^\S+ ', '') } }
$common = @{CADENT_TEST_SIGNALS = '1'; CADENT_LOG_TEXT = '1'}

'== A. vocabulary and snippets, re-read for each dictation'
Remove-Item "$S\data-words\history.db" -ErrorAction SilentlyContinue
$id = & "$PSScriptRoot\run.ps1" -Data words -Clip 03 -Tag 'b2-words' -Env ($common + @{CADENT_ONLY_APP = '__none__'; CADENT_TEST_TEXT = 'ask alison about kubernetis'})
Start-Sleep 5; Dictate $id
Set-Content "$S\data-words\snippets.json" '{"ask alison about kubernetis": "Dear Allison,"}'
Dictate $id
Set-Content "$S\data-words\snippets.json" '{"my sig": "Best, Mike"}'
& $c signal $id quit | Out-Null; Start-Sleep 2; Lines 'b2-words' 'text='
'   history.db: ' + (python -c "import sqlite3,sys; print(' | '.join(f'{r[0]!r} -> {r[1]!r} [{r[2]}:{r[3]}]' for r in sqlite3.connect(sys.argv[1]).execute('select raw_text, cleaned_text, mode, outcome from dictations order by id')))" "$S\data-words\history.db")

'== B. a rule learned after typing fails, used by the next dictation and written to config.json'
Set-Content "$S\data-learn\config.json" (Get-Content "$S\data-words\config.json" -Raw).Replace('}', ', "app_overrides": [], "_comment": "kept"}')
$id = & "$PSScriptRoot\run.ps1" -Data learn -Clip 03 -Tag 'b2-learn' -Env ($common + @{CADENT_TEST_NO_INPUT = 'Slack.exe'})
Start-Sleep 5; Dictate $id; Dictate $id
& $c signal $id quit | Out-Null; Start-Sleep 2; Lines 'b2-learn' 'dictation: audio|notice'
'   config.json now: ' + ((Get-Content "$S\data-learn\config.json" -Raw) -replace '\s+', ' ' -replace '"stt_model": "[^"]*"', '"stt_model": "..."')

'== C. run at login, under a name that is not the installed app''s'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'; $name = 'Cadent (Rust prototype)'
"   before: $((Get-ItemProperty $run).$name)"
$id = & "$PSScriptRoot\run.ps1" -Data learn -Clip 03 -Tag 'b2-login' -Env $common
try {
  Start-Sleep 4; & $c signal $id autostart | Out-Null; Start-Sleep 1
  "   switched on: $((Get-ItemProperty $run).$name)"
  "   config.json autostart: $((Get-Content "$S\data-learn\config.json" -Raw | ConvertFrom-Json).autostart)"
  & $c signal $id autostart | Out-Null; Start-Sleep 1
  "   switched off: '$((Get-ItemProperty $run).$name)'; config.json autostart: $((Get-Content "$S\data-learn\config.json" -Raw | ConvertFrom-Json).autostart)"
} finally {
  Remove-ItemProperty -Path $run -Name $name -ErrorAction SilentlyContinue
  & $c signal $id quit | Out-Null; Start-Sleep 2
}
"   left behind: '$((Get-ItemProperty $run).$name)'"

'== D. the slow-CPU row: two cores and no GPU get the 110M model; eight cores keep v2'
foreach ($cores in '2', '8') {
  $id = & "$PSScriptRoot\run.ps1" -Data slow -Clip 03 -Tag "b2-slow-$cores" -Env ($common + @{CADENT_ONLY_APP = '__none__'; CADENT_TEST_PHYSICAL_CORES = $cores})
  Start-Sleep 5; Dictate $id; & $c signal $id quit | Out-Null; Start-Sleep 2
  "   $cores cores:"; Lines "b2-slow-$cores" 'speech: |text='
}

'== E. a download, stopped part way and resumed'
Remove-Item "$S\data-dl\models" -Recurse -ErrorAction SilentlyContinue
$part = "$S\data-dl\models\transcribe-cpp\parakeet-tdt_ctc-110m-Q8_0.gguf.part"; $file = $part -replace '\.part$', ''
$id = & "$PSScriptRoot\run.ps1" -Data dl -Clip 03 -Tag 'b2-dl-1' -Env ($common + @{CADENT_ONLY_APP = '__none__'})
$w = 0; while (-not (Test-Path $part) -or (Get-Item $part).Length -lt 30MB) { Start-Sleep 1; $w++; if ($w -gt 180) { break } }
Dictate $id
& $c signal $id cancel-download | Out-Null; Start-Sleep 2
"   stopped after $w s with $([math]::Round((Get-Item $part).Length / 1MB)) MiB in the .part file; downloader still running: $([bool](Get-Process cadent-speech -ErrorAction SilentlyContinue))"
& $c signal $id quit | Out-Null; Start-Sleep 2; Lines 'b2-dl-1' 'download|notice|dictation: audio'
$sw = [Diagnostics.Stopwatch]::StartNew()
$id = & "$PSScriptRoot\run.ps1" -Data dl -Clip 03 -Tag 'b2-dl-2' -Env ($common + @{CADENT_ONLY_APP = '__none__'})
$w = 0; while (-not (Test-Path $file)) { Start-Sleep 1; $w++; if ($w -gt 400) { break } }
Start-Sleep 4; Dictate $id; & $c signal $id quit | Out-Null; Start-Sleep 2
"   resumed and finished in $([math]::Round($sw.Elapsed.TotalSeconds)) s; sha256 $((Get-FileHash $file -Algorithm SHA256).Hash.ToLower())"
Lines 'b2-dl-2' 'download|speech: |text=|WARN'

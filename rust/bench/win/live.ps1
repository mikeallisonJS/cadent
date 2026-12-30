# usage: live.ps1   the whole loop on the live desktop, into a window this script opens. Runs only when nobody has touched the machine for a minute, and stops as soon as somebody does.
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"; $out = "$S\out"
Add-Type -AssemblyName System.Windows.Forms
function Idle { [double](& $c idle-seconds | Out-String) }
$idle = Idle; "idle for $idle s"
if ($idle -lt 60) { 'someone is at the machine; nothing was run'; exit 3 }
$saved = Get-Clipboard -Raw; $hadText = $null -ne $saved
Set-Clipboard -Value 'clipboard before dictation'
Remove-Item "$out\target.jsonl" -ErrorAction SilentlyContinue
$target = Start-Process -FilePath $c -ArgumentList 'text-target', "$out\target.jsonl", '100', '0' -PassThru -RedirectStandardOutput "$out\target.out"
Start-Sleep 2
$state = Get-Content "$out\target.out"; "target: $state"
$script:ownEnd = $null
function Step($name, $data, $envs, $combo = '<ctrl>+<cmd>') {
  if ($script:ownEnd -and (Idle) -lt ((Get-Date) - $script:ownEnd).TotalSeconds - 1) { "-- ${name} skipped: someone touched the machine"; return }
  $id = & "$PSScriptRoot\run.ps1" -Data $data -Clip 03 -Tag "live-$name" -Env (@{CADENT_ONLY_APP = 'cadent.exe'; CADENT_TEST_INJECTED_KEYS = '1'; CADENT_LOG_TEXT = '1'} + $envs)
  Start-Sleep 4
  if ($script:ownEnd -and (Idle) -lt ((Get-Date) - $script:ownEnd).TotalSeconds - 1) { "-- ${name} skipped: someone touched the machine"; & $c signal $id quit | Out-Null; return }
  $press = & $c press-keys $combo 1200 $target.Id 2>&1 | Out-String
  Start-Sleep 3
  & $c signal $id quit | Out-Null; Start-Sleep 1
  $script:ownEnd = Get-Date
  "-- ${name}: $($press.Trim()); clipboard now: '$(Get-Clipboard -Raw)'"
  Get-Content "$out\live-$name.log" | Select-String 'dictation|WARN' | ForEach-Object { '   ' + ($_.Line -replace '^\S+ ', '') }
}
if ($state -match 'focused=true') {
  Step 'type' 'type' @{}
  Step 'unicode' 'type' @{CADENT_TEST_TEXT = "naïve café — ✓ 日本語 😀"}
  Step 'paste' 'paste' @{}
  Step 'override' 'override' @{}
  Step 'notify' 'notify' @{}
  Step 'sided' 'type' @{} '<rctrl>+<cmd_r>'
} else { 'the target window did not get the focus; nothing was pressed' }
Start-Sleep 1
if ($hadText) { Set-Clipboard -Value $saved } else { [Windows.Forms.Clipboard]::Clear() }
'clipboard restored'
Wait-Process -Id $target.Id -Timeout 120 -ErrorAction SilentlyContinue
'-- what the target window received'
Get-Content "$out\target.jsonl" -Encoding UTF8

# usage: behave3.ps1   cleanup's failure and lifecycle paths, driven through events with no input sent
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Q3 {
  [StructLayout(LayoutKind.Sequential)] public struct S3 { public uint V, C, S; }
  [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint a, bool i, uint pid);
  [DllImport("kernel32.dll")] public static extern bool GetProcessInformation(IntPtr h, int c, ref S3 s, uint n);
  [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
  public static string Qos(uint pid) { var h = OpenProcess(0x1000, false, pid); var s = new S3 { V = 1 }; bool ok = GetProcessInformation(h, 4, ref s, 12); CloseHandle(h); return ok ? "control=" + s.C + " state=" + s.S : "unreadable"; }
}
'@
function Reset($data, $extra) { $p = "$S\data-$data\config.json"; $cfg = Get-Content $p -Raw | ConvertFrom-Json; $cfg | Add-Member -Force cleanup_mode $true; $cfg | Add-Member -Force paused $false; foreach ($k in $extra.Keys) { $cfg | Add-Member -Force $k $extra[$k] }; $cfg | ConvertTo-Json -Depth 5 | Set-Content $p }
function Dictate($id, $wait = 3) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 300; & $c signal $id up | Out-Null; Start-Sleep $wait }
function Lines($tag, $match) { Get-Content "$S\out\$tag.log" | Select-String $match | ForEach-Object { '   ' + (($_.Line -replace '^\S+ ', '') -replace ' app=\S+', '').Substring(0, [Math]::Min(300, (($_.Line -replace '^\S+ ', '') -replace ' app=\S+', '').Length)) } }
function Servers { @(Get-Process llama-server -ErrorAction SilentlyContinue) }
$model = "$S\models\llm\Qwen3-4B-Instruct-2507-Q4_K_M.gguf"
$base = @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'; CADENT_LOG_TEXT = '1'; CADENT_TEST_TEXT = 'um so I think we should uh ship it on friday'}
$with = $base + @{CADENT_LLAMA_SERVER = "$S\llama-server\llama-server.exe"}

'== A. no llama-server beside the app: cleanup fails to load, dictation stays raw'
Reset 'clean' @{llm_model_path = $model}
$id = & "$PSScriptRoot\run.ps1" -Data clean -Clip 03 -Tag 'b3-noserver' -Env $base
Start-Sleep 5; Dictate $id; & $c signal $id quit | Out-Null; Start-Sleep 2; Lines 'b3-noserver' 'cleanup|notice|text='

'== B. a cleanup model that is neither on disk nor one Cadent knows'
Reset 'clean' @{llm_model_path = "$S\models\llm\my-own-model.gguf"}
$id = & "$PSScriptRoot\run.ps1" -Data clean -Clip 03 -Tag 'b3-nomodel' -Env $with
Start-Sleep 5; & $c signal $id quit | Out-Null; Start-Sleep 2; Lines 'b3-nomodel' 'cleanup|notice'

'== C. the worker killed between dictations; then cleanup toggled off and on again'
Reset 'clean' @{llm_model_path = $model}
$id = & "$PSScriptRoot\run.ps1" -Data clean -Clip 03 -Tag 'b3-kill' -Env $with
$n = 0; while (-not (Servers) -and $n -lt 100) { Start-Sleep -Milliseconds 200; $n++ }; Start-Sleep 5
"   throttling: llama-server $([Q3]::Qos((Servers)[0].Id)); listening on: $((Get-NetTCPConnection -OwningProcess (Servers)[0].Id -State Listen -ErrorAction SilentlyContinue | ForEach-Object { $_.LocalAddress }) -join ',')"
Dictate $id
Servers | Stop-Process -Force; Start-Sleep 1
Dictate $id; Dictate $id
& $c signal $id cleanup | Out-Null; Start-Sleep 1; & $c signal $id cleanup | Out-Null; Start-Sleep 6
Dictate $id
'== D. cleanup switched off while its model is still loading'
& $c signal $id cleanup | Out-Null; Start-Sleep 2
& $c signal $id cleanup | Out-Null; Start-Sleep -Milliseconds 400; & $c signal $id cleanup | Out-Null; Start-Sleep 5
"   servers running after off-during-load: $((Servers).Count)"
& $c signal $id cleanup | Out-Null; Start-Sleep 6
"   servers running after switching on again: $((Servers).Count)"
'== E. the resident process killed outright'
Stop-Process -Id $id -Force; Start-Sleep 2
"   servers still running 2 s later: $((Servers).Count); speech workers: $(@(Get-Process cadent-speech -ErrorAction SilentlyContinue).Count)"
Lines 'b3-kill' 'cleanup|dictation: audio|text=|Cleanup'

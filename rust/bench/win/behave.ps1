# usage: behave.ps1   failure and tray paths, driven without input: no GPU, a worker killed between dictations, a tray click, a polite close, and a resident process killed outright
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $c = "$S\target\release\cadent.exe"
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr after, string c, string t);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@
function Shell($ownerPid) { $h = [IntPtr]::Zero; do { $h = [U]::FindWindowExW([IntPtr]::Zero, $h, 'CadentShell', [NullString]::Value); $p = 0; [void][U]::GetWindowThreadProcessId($h, [ref]$p) } while ($h -ne [IntPtr]::Zero -and $p -ne $ownerPid); $h }
function Dictate($id) { & $c signal $id down | Out-Null; Start-Sleep -Milliseconds 300; & $c signal $id up | Out-Null; Start-Sleep 3 }
function Workers($id) { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$id AND Name='cadent-speech.exe'") }
function Lines($tag) { Get-Content "$S\out\$tag.log" | ForEach-Object { '   ' + ($_ -replace '^\S+ ', '' -replace ' level=\S+', '' -replace ' inject_ms.*', '') } }
$common = @{CADENT_TEST_SIGNALS = '1'; CADENT_ONLY_APP = '__none__'}

'== A. no usable GPU: the Vulkan loader is pointed at a driver list that does not exist'
$id = & "$PSScriptRoot\run.ps1" -Data auto -Clip 03 -Tag 'beh-nogpu' -Env ($common + @{VK_DRIVER_FILES = 'C:\no-such-driver.json'; VK_ICD_FILENAMES = 'C:\no-such-driver.json'})
Start-Sleep 6; Dictate $id; & $c signal $id quit | Out-Null; Start-Sleep 2; Lines 'beh-nogpu'

'== B. the worker is killed between two dictations'
$id = & "$PSScriptRoot\run.ps1" -Data auto -Clip 03 -Tag 'beh-kill' -Env $common
Start-Sleep 5; Dictate $id
Workers $id | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }; Start-Sleep 1
Dictate $id; Dictate $id; & $c signal $id quit | Out-Null; Start-Sleep 2; Lines 'beh-kill'

'== C. a click on the tray icon pauses, and another resumes'
$id = & "$PSScriptRoot\run.ps1" -Data auto -Clip 03 -Tag 'beh-tray' -Env $common
Start-Sleep 5; $h = Shell $id; "   shell window found: $($h -ne [IntPtr]::Zero)"
[void][U]::PostMessageW($h, 0x8001, [IntPtr]::Zero, [IntPtr]0x400); Start-Sleep 1; Dictate $id
"   dictations while paused: $(@(Get-Content "$S\out\beh-tray.log" | Select-String 'dictation:').Count)"
[void][U]::PostMessageW($h, 0x8001, [IntPtr]::Zero, [IntPtr]0x400); Start-Sleep 1; Dictate $id
"   dictations after resuming: $(@(Get-Content "$S\out\beh-tray.log" | Select-String 'dictation:').Count)"

'== D. a polite close (WM_CLOSE, as taskkill without /F and a logoff send) ends the loop and the worker'
[void][U]::PostMessageW($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 3
"   resident alive: $([bool](Get-Process -Id $id -ErrorAction SilentlyContinue)); last line: $((Get-Content "$S\out\beh-tray.log" | Select-Object -Last 1) -replace '^\S+ ', '')"

'== E. the resident process is killed outright'
$id = & "$PSScriptRoot\run.ps1" -Data auto -Clip 03 -Tag 'beh-orphan' -Env $common
Start-Sleep 5; $w = (Workers $id).ProcessId; "   worker $w running: $([bool](Get-Process -Id $w -ErrorAction SilentlyContinue))"
Stop-Process -Id $id -Force; Start-Sleep 2
"   worker still running 2 s later: $([bool](Get-Process -Id $w -ErrorAction SilentlyContinue))"

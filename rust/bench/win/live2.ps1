# usage: live2.ps1
# The checks that need real keys, a real foreground and the clipboard, into windows this script opens and no others. It runs only when nobody has
# touched the machine for two minutes, checks that its own window has the focus immediately before each send, and stops sending as soon as somebody
# else touches the machine. The clipboard is saved first and put back last. Chords are the prototype's own (Ctrl+Alt+F9, Ctrl+Alt+F10, Ctrl+Alt+F8),
# so a Cadent installed on Ctrl+Win is not set off.
param([string]$S = 'C:\Users\djmik\cadent-bench-scratch\rs-win', [string]$Models = 'C:\Users\djmik\cadent-bench-scratch\proto\data\Cadent\models\transcribe-cpp',
  [string]$Clip = 'C:\Users\djmik\cadent-bench-scratch\audio\03.wav', [int]$IdleFirst = 120)
Add-Type -AssemblyName System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class L2 {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static uint Front() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
  public static IntPtr Titled(uint pid, string part) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { var s = new StringBuilder(256); GetWindowTextW(h, s, 256); if (s.ToString().Contains(part)) { found = h; return false; } } return true; }, IntPtr.Zero);
    return found;
  }
}
'@
$A = [Windows.Automation.AutomationElement]; $T = [Windows.Automation.ControlType]
$bin = "$S\target\release"; $c = "$bin\cadent.exe"; $out = "$S\out"; $script:fails = 0; $script:skipped = 0; $script:mine = $null
function Idle { [double](& $c idle-seconds | Out-String) }
function Say($ok, $what) { if (-not $ok) { $script:fails++ }; '{0}  {1}' -f $(if ($ok) { 'ok  ' } else { 'FAIL' }), $what }
function Skip($what) { $script:skipped++; "skip  $what" }
# True while the only input since this script's last send is its own.
function Alone { -not $script:mine -or (Idle) -ge ((Get-Date) - $script:mine).TotalSeconds - 1.5 }
function Sent { $script:mine = Get-Date }
function Wait-For([scriptblock]$test, [double]$seconds = 15) { $until = (Get-Date).AddSeconds($seconds); while ((Get-Date) -lt $until) { $v = & $test; if ($v) { return $v }; Start-Sleep -Milliseconds 100 }; $null }
function Logged($pattern) { if (Test-Path $script:log) { Select-String -Path $script:log -Pattern $pattern -SimpleMatch -ErrorAction SilentlyContinue | Select-Object -Last 1 } }
function Config { Get-Content "$dir\config.json" -Raw | ConvertFrom-Json }
function Set-Config([hashtable]$fields) { $cfg = @{ hotkey = '<ctrl>+<alt>+f9'; hotkey_mode = 'hold'; cleanup_hotkey = '<ctrl>+<alt>+f10'; stt_model = 'parakeet-tdt-0.6b-v2'; setup_complete = $true; cleanup_mode = $false
    llm_model_path = "$dir\models\llm\none.gguf"; app_overrides = @() }; foreach ($k in $fields.Keys) { $cfg[$k] = $fields[$k] }; $cfg | ConvertTo-Json -Depth 5 | Set-Content "$dir\config.json" -Encoding UTF8 }
function Start-Resident([hashtable]$more = @{}) {
  $vars = @{ CADENT_DATA_DIR = $dir; CADENT_NO_TOASTS = '1'; CADENT_TEST_SIGNALS = '1'; CADENT_FAKE_MIC = $Clip; CADENT_LOG_TEXT = '1'; CADENT_ONLY_APP = 'cadent.exe'; CADENT_TEST_INJECTED_KEYS = '1'
    CADENT_SETTINGS = "$bin\cadent-settings.exe"; CADENT_UI_NO_MIC = '1'; CADENT_UI_AT = '60,60' }
  foreach ($k in $more.Keys) { $vars[$k] = $more[$k] }
  foreach ($k in @($vars.Keys)) { if ($null -eq $vars[$k]) { $vars.Remove($k) } }
  foreach ($k in $vars.Keys) { Set-Item "env:$k" $vars[$k] }
  $script:log = "$dir\cadent-rs.log"; Remove-Item $script:log -ErrorAction SilentlyContinue
  $script:resident = Start-Process -FilePath $c -PassThru -WindowStyle Hidden
  foreach ($k in $vars.Keys) { Remove-Item "env:$k" }
  [void](Wait-For { Logged 'hotkey: ' } 15); Start-Sleep 5
}
function Stop-Resident { & $c signal $script:resident.Id quit | Out-Null; [void]$script:resident.WaitForExit(15000) }
# Hold a chord, but only while a window of `$into` has the focus and nobody else is at the machine.
function Press($combo, $ms, $into) {
  if (-not (Alone)) { return 'someone touched the machine' }
  if ([L2]::Front() -ne $into) { return 'my window does not have the focus' }
  $r = & $c press-keys $combo $ms $into 2>&1 | Out-String; Sent; if ($r.Trim()) { $r.Trim() } else { '' }
}
function Received { if (Test-Path "$out\target2.jsonl") { @(Get-Content "$out\target2.jsonl" -Encoding UTF8) } else { @() } }
# What the box held each time it stopped changing: one line for each insertion.
function Insertions { $rows = @(Received | ForEach-Object { try { $_ | ConvertFrom-Json } catch {} } | Where-Object { $null -ne $_.text }); for ($i = 0; $i -lt $rows.Count; $i++) { if ($i -eq $rows.Count - 1 -or $rows[$i + 1].t - $rows[$i].t -gt 0.5) { "   '$($rows[$i].text)'" } } }
function Find($root, $type, $name) { $root.FindFirst([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, $T::$type)), (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name))))) }
function Like($root, $type, $pattern) { $root.FindAll([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, $T::$type))) | Where-Object { $_.Current.Name -like $pattern } | Select-Object -First 1 }
function Window-Of($kind) { Get-CimInstance Win32_Process -Filter "Name='cadent-settings.exe' AND ParentProcessId=$($script:resident.Id)" | Where-Object { $_.CommandLine -like "*--window $kind*" } | Select-Object -First 1 }
function Root($kind) { $p = Window-Of $kind; if ($p) { $A::RootElement.FindFirst([Windows.Automation.TreeScope]::Children, (New-Object Windows.Automation.PropertyCondition($A::ProcessIdProperty, [int]$p.ProcessId))) } }

if (Get-Process cadent -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$S\*" }) { 'a scratch copy of the prototype is already running; nothing was run'; exit 2 }
$idle = Idle; "idle for $([math]::Round($idle)) s"
if ($idle -lt $IdleFirst) { "someone has been at the machine in the last $IdleFirst s; nothing was run"; exit 3 }
$dir = "$S\data-live"; if ($dir -notlike '*cadent-bench-scratch*') { throw 'not a scratch data directory' }
Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue; New-Item -ItemType Directory -Force "$dir\models\transcribe-cpp" | Out-Null
Get-ChildItem $Models -Filter *.gguf | ForEach-Object { New-Item -ItemType HardLink -Path "$dir\models\transcribe-cpp\$($_.Name)" -Target $_.FullName | Out-Null }
$saved = Get-Clipboard -Raw; $hadText = $null -ne $saved
try {
  Remove-Item "$out\target2.jsonl" -ErrorAction SilentlyContinue
  $target = Start-Process -FilePath $c -ArgumentList 'text-target', "$out\target2.jsonl", '420', '0' -PassThru -RedirectStandardOutput "$out\target2.out"
  Sent; Start-Sleep 2
  $focused = (Get-Content "$out\target2.out") -match 'focused=true'
  Say ([bool]$focused -and [L2]::Front() -eq $target.Id) 'a text box of my own has the focus'
  if ($focused) {
    '-- the dictation chord through the keyboard hook: typing'
    Set-Config @{}; Start-Resident
    $before = (Received).Count; $r = Press '<ctrl>+<alt>+f9' 1200 $target.Id; Start-Sleep 3
    Say ((Logged 'dictation: audio_s') -like '*outcome=Inserted*' -and (Received).Count -gt $before) "held Ctrl+Alt+F9, let go, and the text was typed into the box $r"
    Stop-Resident
    Start-Resident @{ CADENT_TEST_TEXT = 'naïve café — ✓ 日本語 😀' }
    $r = Press '<ctrl>+<alt>+f9' 1200 $target.Id; Start-Sleep 3
    Say ([bool]((Received) -join "`n" | Select-String -SimpleMatch '日本語 😀')) "accents, a dash, CJK and an emoji arrive whole $r"
    Stop-Resident

    '-- paste, with the clipboard put back'
    Set-Config @{ app_overrides = @(@{ process = 'cadent.exe'; strategy = 'clipboard' }) }; Start-Resident
    Set-Clipboard -Value 'what was on the clipboard'
    $before = (Received).Count; $r = Press '<ctrl>+<alt>+f9' 1200 $target.Id; Start-Sleep 4
    Say ((Logged 'dictation: audio_s') -like '*outcome=Inserted*' -and (Received).Count -gt $before -and (Get-Clipboard -Raw) -eq 'what was on the clipboard') "a rule that says paste pastes, and the clipboard holds what it held: '$(Get-Clipboard -Raw)' $r"
    Stop-Resident

    '-- the cleanup chord through the hook, and a notification'
    Set-Config @{}; Start-Resident @{ CADENT_NO_TOASTS = $null }
    $r = Press '<ctrl>+<alt>+f10' 150 $target.Id
    $on = Wait-For { if ((Config).cleanup_mode -eq $true) { $true } } 5
    $toast = Wait-For { $A::RootElement.FindAll([Windows.Automation.TreeScope]::Children, [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.ClassName -eq 'Windows.UI.Core.CoreWindow' -and $_.Current.Name -like '*notification*' } | ForEach-Object { $_.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -like '*leanup*' } | Select-Object -First 1 } | Select-Object -First 1 } 6
    Say ([bool]$on) "a tap of Ctrl+Alt+F10 turned cleanup on $r"
    if ($toast) { Say $true "a notification was on screen: '$($toast.Current.Name)'" } else { Skip 'no notification could be found on screen through UI Automation (notifications may be off, or do-not-disturb on)' }
    Start-Sleep 2; $r = Press '<ctrl>+<alt>+f10' 150 $target.Id
    Say ([bool](Wait-For { if ((Config).cleanup_mode -eq $false) { $true } } 5)) "and a second tap turned it off $r"
    Stop-Resident

    '-- a rule learned from a typing failure'
    Set-Config @{}; Start-Resident @{ CADENT_TEST_TYPING_FAILS = '1' }
    Set-Clipboard -Value 'what was on the clipboard'
    $r = Press '<ctrl>+<alt>+f9' 1200 $target.Id; Start-Sleep 4
    $first = Logged 'dictation: audio_s'
    Say ($first -like '*outcome=Fallback*' -and (Config).app_overrides.process -contains 'cadent.exe') "typing came up short, the paste landed, and a rule for the app was written (learned: $(((Config).app_overrides | Where-Object process -eq 'cadent.exe').learned)) $r"
    $r = Press '<ctrl>+<alt>+f9' 1200 $target.Id; Start-Sleep 4
    Say ((Logged 'dictation: audio_s') -like '*outcome=Inserted*' -and (Get-Clipboard -Raw) -eq 'what was on the clipboard') "the next dictation into it pastes at once, clipboard restored $r"
    & $c signal $resident.Id notice | Out-Null
    $opened = Wait-For { $w = Root 'settings'; if ($w) { $w.FindAll([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, $T::ListItem))) | Where-Object { $_.Current.Name -like 'cadent.exe*learned*' -and $_.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected } | Select-Object -First 1 } } 10
    Say ([bool]$opened) "the click the 'learned' notification reports opens App overrides on that rule: '$($opened.Current.Name)'"
    $w = Root 'settings'; if ($w) { $w.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close(); Start-Sleep 1 }
    Stop-Resident

    '-- the settings window: recording a chord, Tab, the file dialog'
    Set-Config @{}; Start-Resident
    & $c signal $resident.Id settings | Out-Null
    $root = Wait-For { $w = Root 'settings'; if ($w -and (Find $w 'TabItem' 'Hotkeys')) { $w } } 15
    $wpid = [uint32](Window-Of 'settings').ProcessId
    Start-Sleep 1
    if ([L2]::Front() -ne $wpid -and (Alone)) { try { $root.SetFocus() } catch {}; Sent; Start-Sleep -Milliseconds 500 }
    if ([L2]::Front() -ne $wpid) { Skip 'the settings window did not get the foreground, so nothing was typed into it' } else {
      (Find $root 'TabItem' 'Hotkeys').GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 400
      $order = @()
      foreach ($n in 1..7) { if (-not (Alone) -or [L2]::Front() -ne $wpid) { break }; [Windows.Forms.SendKeys]::SendWait('{TAB}'); Sent; Start-Sleep -Milliseconds 250; $order += $A::FocusedElement.Current.Name }
      Say (($order -join ' | ') -like 'Settings sections*Dictation hotkey*Hotkey mode*Cleanup hotkey*Tell left from right*Minimum hold*') "Tab on the live window visits: $($order -join ' | ')"
      (Like $root 'Button' 'Dictation hotkey:*').GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 500
      $listening = [bool](Like $root 'Button' '*Press your keys*')
      $r = Press '<ctrl>+<alt>+f8' 400 $wpid; Start-Sleep 1
      Say ($listening -and (Config).hotkey -eq '<ctrl>+<alt>+f8' -and [bool](Logged 'hotkey: now <ctrl>+<alt>+f8')) "the button listened, Ctrl+Alt+F8 was pressed, and the chord was written and bound: '$((Like $root 'Button' 'Dictation hotkey:*').Current.Name)' $r"
      (Find $root 'TabItem' 'Speech & cleanup').GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 400
      $path = (Config).llm_model_path
      (Find $root 'ComboBox' 'Cleanup model').GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand(); Start-Sleep -Milliseconds 500
      $choose = Wait-For { Like $root 'ListItem' 'Choose a file*' } 3
      if ($choose) {
        $pick = [powershell]::Create().AddScript({ param($e) $e.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select() }).AddArgument($choose); $async = $pick.BeginInvoke()
        $dialog = Wait-For { $h = [L2]::Titled($wpid, 'Choose a cleanup model'); if ($h -ne [IntPtr]::Zero) { $h } } 8
        Say ([bool]$dialog) 'Choose a file… opens the system file dialog, owned by the settings window'
        if ($dialog) { [void][L2]::PostMessageW($dialog, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 1 }
        Say ((Config).llm_model_path -eq $path) 'closing the dialog changes nothing'
        try { [void]$pick.EndInvoke($async) } catch {}; $pick.Dispose()
      } else { Skip 'the cleanup model list did not open' }
    }
    Start-Sleep 1
    if ($root) {
      '-- Copy in the history window'
      $root.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close(); Start-Sleep 1
      & $c signal $resident.Id history | Out-Null
      $history = Wait-For { $w = Root 'history'; if ($w -and (Find $w 'Edit' 'Search dictations')) { $w } } 15
      $row = Wait-For { $history.FindAll([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, $T::ListItem))) | Select-Object -First 1 } 5
      if ($row) {
        $row.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 400
        Set-Clipboard -Value 'what was on the clipboard'
        (Find $history 'Button' 'Copy raw').GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 700
        $copied = Get-Clipboard -Raw
        Say ($copied -and $copied -ne 'what was on the clipboard' -and $row.Current.Name -like "*$($copied.Substring(0, [math]::Min(20, $copied.Length)))*") "Copy raw put the dictation on the clipboard: '$copied'"
      } else { Skip 'the history window had no row to copy' }
      $history.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close()
    }
    Stop-Resident
  }
} finally {
  if ($script:resident -and -not $script:resident.HasExited) { & $c signal $script:resident.Id quit | Out-Null; [void]$script:resident.WaitForExit(10000) }
  if ($hadText) { Set-Clipboard -Value $saved } else { [Windows.Forms.Clipboard]::Clear() }
  'the clipboard is as it was'
  if ($target -and -not $target.HasExited) { Stop-Process -Id $target.Id -Force }
}
'-- what the text box held after each insertion'
Insertions
Say (-not (Get-Process cadent, cadent-settings, cadent-speech -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$S\*" })) 'nothing of the prototype is left running'
"$script:fails failed, $script:skipped skipped"

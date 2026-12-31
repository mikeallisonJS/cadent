# usage: windows.ps1 [-Wizard]
# The resident process and its windows together, on scratch data directories. Nothing here types or clicks: the resident process is driven by its
# test signals, and the windows by UI Automation's own actions (Invoke, Toggle, Select, SetValue) on windows this script opened, which need no focus.
# Default run: open and raise the settings window, change settings and watch the resident process apply each without a restart, a rule learned by the
# resident process appearing in the open window, the history window following a dictation, and everything gone after close.
# -Wizard: a first run with no model: the wizard opens by itself, a download is cancelled and resumed, and Finish completes setup.
param([switch]$Wizard, [string]$S = 'C:\Users\djmik\cadent-bench-scratch\rs-win', [string]$Models = 'C:\Users\djmik\cadent-bench-scratch\proto\data\Cadent\models\transcribe-cpp',
  [string]$Clip = 'C:\Users\djmik\cadent-bench-scratch\audio\03.wav')
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [Windows.Automation.AutomationElement]; $T = [Windows.Automation.ControlType]
$bin = "$S\target\release"; $script:fails = 0
function Say($ok, $what) { if (-not $ok) { $script:fails++ }; '{0}  {1}' -f $(if ($ok) { 'ok  ' } else { 'FAIL' }), $what }
function Memory($id) {
  $r = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$id"
  if ($r) { 'private_ws={0:N1} commit={1:N1} MiB' -f ($r.WorkingSetPrivate / 1MB), ($r.PrivateBytes / 1MB) } else { 'gone' }
}
function Wait-For([scriptblock]$test, [double]$seconds = 15) {
  $until = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $until) { $v = & $test; if ($v) { return $v }; Start-Sleep -Milliseconds 100 }
  $null
}
function Logged($pattern) { Select-String -Path $script:log -Pattern $pattern -SimpleMatch -ErrorAction SilentlyContinue | Select-Object -Last 1 }
function Wait-Log($pattern, [double]$seconds = 20) { Wait-For { Logged $pattern } $seconds }
function Count-Log($pattern) { @(Select-String -Path $script:log -Pattern $pattern -SimpleMatch -ErrorAction SilentlyContinue).Count }
function Signal($name) { & "$bin\cadent.exe" signal $script:resident.Id $name | Out-Null; Start-Sleep -Milliseconds 150 }
function Windows-Of($kind) { @(Get-CimInstance Win32_Process -Filter "Name='cadent-settings.exe' AND ParentProcessId=$($script:resident.Id)" | Where-Object { $_.CommandLine -like "*--window $kind*" }) }
function Root($kind) {
  $p = Windows-Of $kind | Select-Object -First 1; if (-not $p) { return $null }
  $A::RootElement.FindFirst([Windows.Automation.TreeScope]::Children, (New-Object Windows.Automation.PropertyCondition($A::ProcessIdProperty, [int]$p.ProcessId)))
}
function Find($root, $type, $name) {
  $c = New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, $T::$type)), (New-Object Windows.Automation.PropertyCondition($A::NameProperty, $name)))
  $root.FindFirst([Windows.Automation.TreeScope]::Descendants, $c)
}
function All($root, $type) { $root.FindAll([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.PropertyCondition($A::ControlTypeProperty, $T::$type))) }
function Texts($root) { @(All $root 'Text' | ForEach-Object { $_.Current.Name }) }
function Has-Text($root, $part) { [bool](Texts $root | Where-Object { $_ -like "*$part*" }) }
function Invoke($e) { $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 250 }
function Toggle($e) { $e.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle(); Start-Sleep -Milliseconds 250 }
function Go-To($e) { $e.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 300 }
function Pick($root, $combo, $choice) {
  $c = Find $root 'ComboBox' $combo
  $c.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand(); Start-Sleep -Milliseconds 400
  $item = Wait-For { All $root 'ListItem' | Where-Object { $_.Current.Name -like "*$choice*" } | Select-Object -First 1 } 3
  if ($item) { Go-To $item } else { "      (no choice like '$choice' in '$combo')" }
}
function Config($dir) { Get-Content "$dir\config.json" -Raw | ConvertFrom-Json }
function Start-Resident($dir, [hashtable]$more = @{}) {
  $vars = @{ CADENT_DATA_DIR = $dir; CADENT_NO_TOASTS = '1'; CADENT_TEST_SIGNALS = '1'; CADENT_FAKE_MIC = $Clip; CADENT_TEST_NO_INPUT = 'testapp.exe'; CADENT_LOG_TEXT = '1'
    CADENT_SETTINGS = "$bin\cadent-settings.exe"; CADENT_UI_NO_ACTIVATE = '1'; CADENT_UI_NO_MIC = '1'; CADENT_UI_AT = '60,60' } + $more
  foreach ($k in $vars.Keys) { Set-Item "env:$k" $vars[$k] }
  $script:log = "$dir\cadent-rs.log"; Remove-Item $script:log -ErrorAction SilentlyContinue
  $script:resident = Start-Process -FilePath "$bin\cadent.exe" -PassThru -WindowStyle Hidden
  foreach ($k in $vars.Keys) { Remove-Item "env:$k" }
}
function Dictate() { $before = Count-Log 'dictation: audio_s'; Signal down; Start-Sleep -Milliseconds 600; Signal up; [void](Wait-For { (Count-Log 'dictation: audio_s') -gt $before } 30); Logged 'dictation: audio_s' }
function Fresh($name) {
  $dir = "$S\data-$name"; if ($dir -notlike '*cadent-bench-scratch*') { throw 'not a scratch data directory' }
  Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue; New-Item -ItemType Directory -Force $dir | Out-Null; $dir
}
if (Get-Process cadent -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$S\*" }) { 'a scratch copy of the prototype is already running; not starting another'; exit 2 }

if (-not $Wizard) {
  $dir = Fresh 'win'
  New-Item -ItemType Directory -Force "$dir\models\transcribe-cpp" | Out-Null
  Get-ChildItem $Models -Filter *.gguf | ForEach-Object { New-Item -ItemType HardLink -Path "$dir\models\transcribe-cpp\$($_.Name)" -Target $_.FullName | Out-Null }
  '{"hotkey": "<ctrl>+<alt>+f9", "cleanup_hotkey": "<ctrl>+<alt>+f10", "stt_model": "parakeet-tdt-0.6b-v2", "setup_complete": true}' | Set-Content "$dir\config.json" -Encoding UTF8
  Start-Resident $dir
  Say ([bool](Wait-Log 'hotkey: <ctrl>+<alt>+f9')) 'the resident process is up on the scratch directory'
  [void](Wait-For { Logged 'dictation' ; $true } 1); Start-Sleep 6
  "      resident idle, no window: $(Memory $resident.Id)"
  Say (-not (Windows-Of 'wizard')) 'a set-up machine opens no wizard'

  $sw = [Diagnostics.Stopwatch]::StartNew(); Signal settings
  $root = Wait-For { $r = Root 'settings'; if ($r -and (Find $r 'TabItem' 'General')) { $r } } 15
  Say ([bool]$root) ("the tray's Settings command opens the window ({0:N0} ms from the command to a window UI Automation can read)" -f $sw.Elapsed.TotalMilliseconds)
  Say ([bool](Wait-Log 'window: settings shown' 5)) 'the window says it is on screen'
  $first = (Windows-Of 'settings')[0].ProcessId
  "      settings window open: window $(Memory $first); resident $(Memory $resident.Id)"

  $env:CADENT_DATA_DIR = $dir; $second = Start-Process -FilePath "$bin\cadent.exe" -PassThru -WindowStyle Hidden; Remove-Item env:CADENT_DATA_DIR
  [void]$second.WaitForExit(10000)
  Say ([bool](Wait-Log 'window: settings raised' 5) -and @(Windows-Of 'settings').Count -eq 1 -and (Windows-Of 'settings')[0].ProcessId -eq $first) 'starting Cadent again raises the window that is open and starts no second one'
  Signal settings
  Say ((Count-Log 'window: settings raised') -eq 2 -and @(Windows-Of 'settings').Count -eq 1) 'asking for the window again raises it too'

  $first_report = Dictate
  Say ($first_report -like '*outcome=Fallback*') 'a dictation into an app with no rule falls back from typing'
  Say ([bool](Wait-Log 'Pasting into' 5) -or (Config $dir).app_overrides.process -contains 'testapp.exe') 'the resident process learns a rule and writes it'
  Go-To (Find $root 'TabItem' 'App overrides')
  $row = Wait-For { All $root 'ListItem' | Where-Object { $_.Current.Name -like 'testapp.exe*learned*' } | Select-Object -First 1 } 5
  Say ([bool]$row) "the learned rule shows in the open window: '$($row.Current.Name)'"
  Say ([bool](Wait-For { Find $root 'ComboBox' 'Running apps' } 5)) 'the app box offers what the resident process says is running'

  Go-To (Find $root 'TabItem' 'Hotkeys')
  Pick $root 'Hotkey mode' 'Hold to dictate'
  Say ([bool](Wait-Log 'hotkey: now <ctrl>+<alt>+f9 (hold)' 5) -and (Config $dir).hotkey_mode -eq 'hold') 'a new hotkey mode is written and the chord is listened for again, with no restart'
  $spin = Find $root 'Spinner' 'Minimum hold'
  $spin.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern).SetValue(350); Start-Sleep -Milliseconds 400
  Say ((Config $dir).min_hold_ms -eq 350 -and (Count-Log 'hotkey: now') -ge 2) 'the minimum hold is set through the spin box and applied'

  Go-To (Find $root 'TabItem' 'General')
  Toggle (Find $root 'CheckBox' 'Show overlay while dictating')
  Say ((Config $dir).show_overlay -eq $false -and [bool](Wait-Log 'overlay: true' 5)) 'the overlay switch is written and applied'
  Pick $root 'Theme' 'Dark'
  Say ((Config $dir).theme -eq 'dark' -and [bool](Wait-Log 'theme: true' 5)) 'the theme is written and the pill is told'
  $run = { [bool](Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Cadent (Rust prototype)' -ErrorAction SilentlyContinue) }
  Signal autostart
  $ticked = Wait-For { $b = Find $root 'CheckBox' 'Start with Windows'; if ($b.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq 'On') { $true } } 5
  Say ([bool]$ticked -and (& $run)) 'run at login switched on from the tray ticks the box in the open window'
  Toggle (Find $root 'CheckBox' 'Start with Windows')
  Say ([bool](Wait-Log 'autostart: true' 5) -and [bool](Wait-For { -not (& $run) } 5) -and (Config $dir).autostart -eq $false) 'unticking it in the window takes the login entry away again'
  Go-To (Find $root 'TabItem' 'Speech & cleanup')
  Invoke (Find $root 'Button' 'Show advanced')
  $loads = Count-Log 'config: read again'
  Pick $root 'Speech runtime' 'Processor only'
  Say ((Config $dir).stt_device -eq 'cpu' -and [bool](Wait-For { (Count-Log 'speech: true') -ge 1 } 5)) 'the speech runtime is written and the speech worker is replaced'
  Start-Sleep 4
  $after = Dictate
  Say ($after -like '*outcome=Inserted*') "a dictation after all that still lands, by the learned rule: $(($after.Line -split 'dictation: ')[1])"

  Signal history
  $history = Wait-For { $r = Root 'history'; if ($r -and (Find $r 'Edit' 'Search dictations')) { $r } } 15
  Say ([bool]$history) 'the tray''s History command opens the history window, a process of its own'
  $rows = { @(All $history 'ListItem').Count }
  $before = & $rows; [void](Dictate)
  Say ([bool](Wait-For { (& $rows) -gt $before } 5)) "a new dictation appears in the open history window ($before rows, then $(& $rows))"
  Say (@(Windows-Of 'settings').Count -eq 1 -and @(Windows-Of 'history').Count -eq 1) 'two windows, two processes'

  $root.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close()
  Say ([bool](Wait-Log 'window: settings closed' 10) -and -not (Get-Process -Id $first -ErrorAction SilentlyContinue)) 'closing the settings window ends its process'
  Start-Sleep 2
  "      settings window closed: resident $(Memory $resident.Id)"
  $h = (Windows-Of 'history')[0].ProcessId
  Signal quit; [void]$resident.WaitForExit(15000)
  Say ($resident.HasExited -and [bool](Wait-For { -not (Get-Process -Id $h -ErrorAction SilentlyContinue) } 10)) 'quitting Cadent closes the window that was still open'
} else {
  $dir = Fresh 'wiz'
  Start-Resident $dir
  $root = Wait-For { $r = Root 'wizard'; if ($r -and (Find $r 'Button' 'Next')) { $r } } 20
  Say ([bool]$root -and [bool](Logged 'window: wizard opening')) 'a first run with no model opens the wizard by itself'
  Say (-not (Logged 'download:')) 'and downloads nothing unasked'
  Say (Has-Text $root 'Welcome to Cadent') 'page 1 is the welcome'
  Signal down; Start-Sleep -Milliseconds 400; Signal up; Start-Sleep 1
  Say ((Count-Log 'dictation: audio_s') -eq 0) 'the hotkey does nothing while setup is owed'
  Invoke (Find $root 'Button' 'Next')
  Say (Has-Text $root 'Microphone & basics') 'Next goes to the basics'
  Toggle (Find $root 'CheckBox' 'Start with Windows')
  Say ((Config $dir).autostart -eq $true) 'run at login is written from the wizard'
  Toggle (Find $root 'CheckBox' 'Start with Windows')
  Say ((Config $dir).autostart -eq $false -and -not (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Cadent (Rust prototype)' -ErrorAction SilentlyContinue)) 'and taken back, with no login entry left'
  Invoke (Find $root 'Button' 'Next')
  $next = Find $root 'Button' 'Next'
  Say ((Has-Text $root 'Speech model') -and -not $next.Current.IsEnabled -and [bool](Find $root 'Button' 'Skip for now')) 'the model page holds Next and offers Skip'
  Pick $root 'Model' 'Parakeet 110M'
  Invoke (Find $root 'Button' 'Download model')
  Say ([bool](Wait-Log 'download: speech model starting' 20)) 'Download model starts the resident process''s downloader'
  $bar = Wait-For { All $root 'ProgressBar' | Select-Object -First 1 } 10
  $moved = Wait-For { if ((Texts $root) -match 'Downloading… [1-9]') { $true } } 60
  Say ([bool]$bar -and [bool]$moved) "progress is shown: '$((Texts $root) -match 'Downloading' | Select-Object -First 1)'"
  Say (-not (Find $root 'Button' 'Skip for now')) 'Skip leaves while the download runs'
  Invoke (Find $root 'Button' 'Cancel download')
  Say ([bool](Wait-For { Has-Text $root 'Download cancelled.' } 20)) 'Cancel download stops it'
  $part = Get-ChildItem "$dir\models\transcribe-cpp" -Filter *.part -ErrorAction SilentlyContinue | Select-Object -First 1
  Say ([bool]$part -and -not (Find $root 'Button' 'Next').Current.IsEnabled) "what arrived is kept ($([math]::Round($part.Length / 1MB)) MB) and Next still waits"
  Invoke (Find $root 'Button' 'Download model')
  $ready = Wait-For { Has-Text $root 'Speech model ready.' } 600
  Say ([bool]$ready -and [bool](Logged 'starting at')) "the download carries on from there and finishes: $((Select-String -Path $log -Pattern 'starting at' | Select-Object -Last 1).Line -replace '.*download: ', '')"
  Say ((Config $dir).stt_model -eq 'parakeet-tdt_ctc-110m' -and (Find $root 'Button' 'Next').Current.IsEnabled) 'the chosen model is written and Next opens'
  Invoke (Find $root 'Button' 'Next')
  Say (Has-Text $root 'Hold Ctrl+Win, say something') 'the hotkey page names the chord'
  Start-Sleep 5
  $try = Dictate
  $status = Wait-For { Texts $root | Where-Object { $_ -like 'Inserted * word*' } | Select-Object -First 1 } 5
  Say ($try -like '*outcome=*' -and [bool]$status) "the hotkey can be tried on that page, and the page says what the pill did: '$status'"
  Invoke (Find $root 'Button' 'Next')
  Say ((Has-Text $root "You're set up") -and (Has-Text $root 'Speech model: Fastest')) 'the last page sums up what was chosen'
  $w = (Windows-Of 'wizard')[0].ProcessId
  Invoke (Find $root 'Button' 'Finish')
  Say ([bool](Wait-Log 'setup: finished, complete=true' 10) -and (Config $dir).setup_complete -eq $true) 'Finish completes setup'
  Say ([bool](Wait-For { -not (Get-Process -Id $w -ErrorAction SilentlyContinue) } 10)) 'and the wizard''s process is gone'
  Start-Sleep 1
  $report = Dictate
  Say ($report -like '*outcome=*' -and $report -notlike '*NotReady*') "dictation carries on after Finish: $(($report.Line -split 'dictation: ')[1])"
  Signal quit; [void]$resident.WaitForExit(15000)
  Say $resident.HasExited 'the resident process quits cleanly'
}
Start-Sleep 1
Say (-not (Get-Process cadent, cadent-settings, cadent-speech -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$S\*" })) 'nothing of the prototype is left running'
"$script:fails failed"

# usage: alerts.ps1 -Exe <cadent-settings.exe> -Data <scratch data dir>
# Shows that Cadent's windows say things aloud through the API a screen reader listens on, without starting a screen reader.
# It opens the wizard and then the settings window on a scratch data directory, without activating either, subscribes to UI Automation's
# LiveRegionChanged event on that window only, uses one control through its UI Automation pattern (no keys, no mouse), and prints what was
# announced: the name of the element the event came from. The clipboard is not touched.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Data)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -ReferencedAssemblies UIAutomationClient, UIAutomationTypes, System.Collections.Concurrent @'
using System; using System.Collections.Concurrent; using System.Windows.Automation;
public static class Heard {
  public static ConcurrentQueue<string> Said = new ConcurrentQueue<string>();
  public static AutomationEventHandler Handler = new AutomationEventHandler(On);
  static void On(object sender, AutomationEventArgs e) {
    try { var el = (AutomationElement)sender;
      Said.Enqueue(el.Current.Name); }
    catch (Exception x) { Said.Enqueue("(element gone: " + x.Message + ")"); }
  }
  public static void Listen(AutomationElement window) {
    Automation.AddAutomationEventHandler(AutomationElementIdentifiers.LiveRegionChangedEvent, window, TreeScope.Subtree, Handler);
  }
}
'@
$ErrorActionPreference = 'Stop'
function Open($window, $pane) {
  $env:CADENT_UI_NO_ACTIVATE = '1'; $env:CADENT_UI_NO_MIC = '1'; $env:CADENT_UI_AT = '60,60'; $env:CADENT_UI_QUIT_AFTER = '25'
  $list = @('--data-dir', $Data, '--window', $window); if ($pane) { $list += '--pane', $pane }
  $p = Start-Process $Exe -ArgumentList $list -PassThru
  $deadline = (Get-Date).AddSeconds(10); $root = $null
  while (-not $root -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 200; $p.Refresh()
    if ($p.MainWindowHandle -ne 0) { $root = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle) } }
  if (-not $root) { throw "no window from $window" }
  Start-Sleep -Milliseconds 800; [Heard]::Listen($root); return $p, $root
}
function Named($root, $name, $type) {
  $c = New-Object Windows.Automation.AndCondition (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), $name),
    (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), $type)
  $root.FindFirst([Windows.Automation.TreeScope]::Descendants, $c)
}
function Press($root, $name) {
  $b = Named $root $name ([Windows.Automation.ControlType]::Button); if (-not $b) { throw "no button named $name" }
  $b.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Said($wait) { Start-Sleep -Milliseconds $wait; $out = @(); $x = $null; while ([Heard]::Said.TryDequeue([ref]$x)) { $out += $x }; $out }
$fore = (Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();' -Name F -Namespace W -PassThru)::GetForegroundWindow()

'== the wizard: Next is used through its Invoke pattern'
$p, $root = Open 'wizard' ''
'before anything is used: ' + ((Said 600) -join ' ; ')
Press $root 'Next'; 'after Next:  ' + ((Said 1200) -join ' ; ')
Press $root 'Back'; 'after Back:  ' + ((Said 1200) -join ' ; ')
[Windows.Automation.Automation]::RemoveAllEventHandlers(); Stop-Process -Id $p.Id; $p.WaitForExit()

'== the settings window, Vocabulary: a term is added and removed through Invoke patterns'
$p, $root = Open 'settings' 'vocabulary'
'before anything is used: ' + ((Said 600) -join ' ; ')
$row = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), ([Windows.Automation.ControlType]::ListItem)))
if ($row) { 'first row: ' + $row.Current.Name
  $pattern = $null
  if ($row.TryGetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern, [ref]$pattern)) { $pattern.Select() }
  elseif ($row.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) { $pattern.Invoke() }
  Start-Sleep -Milliseconds 500
  Press $root 'Remove'; 'after Remove: ' + ((Said 1500) -join ' ; ')
  Press $root 'Undo';   'after Undo:   ' + ((Said 1500) -join ' ; ')
} else { 'no row was found in the table' }
[Windows.Automation.Automation]::RemoveAllEventHandlers(); Stop-Process -Id $p.Id; $p.WaitForExit()
'foreground window unchanged: ' + ($fore -eq [W.F]::GetForegroundWindow())
'left running: ' + @(Get-Process cadent-settings -ErrorAction SilentlyContinue).Count

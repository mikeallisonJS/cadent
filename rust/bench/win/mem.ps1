# usage: mem.ps1 -ProcessId <pid> [-Samples 13] [-Interval 10]   private working set, working set, commit and CPU of the process tree
param([int]$ProcessId, [int]$Samples = 1, [int]$Interval = 10)
function Tree($id) { $id; Get-CimInstance Win32_Process -Filter "ParentProcessId=$id" | ForEach-Object { Tree $_.ProcessId } }
function Cpu($ids) { ($ids | ForEach-Object { (Get-Process -Id $_ -ErrorAction SilentlyContinue).TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum }
$ids = @(Tree $ProcessId); $c0 = Cpu $ids; $w = [Diagnostics.Stopwatch]::StartNew()
for ($i = 1; $i -le $Samples; $i++) {
  if ($Samples -gt 1) { Start-Sleep -Seconds $Interval }
  $ids = @(Tree $ProcessId); $sum = @{p = 0; w = 0; c = 0}; $parts = @()
  foreach ($id in $ids) {
    $r = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$id"
    if ($r) { $sum.p += $r.WorkingSetPrivate; $sum.w += $r.WorkingSet; $sum.c += $r.PrivateBytes
      $parts += ('{0}:{1} pws={2:N1} ws={3:N1} commit={4:N1}' -f $r.Name, $id, ($r.WorkingSetPrivate/1MB), ($r.WorkingSet/1MB), ($r.PrivateBytes/1MB)) }
  }
  't+{0,4:N0}s procs={1} private_ws={2:N1} ws={3:N1} commit={4:N1} MiB  [{5}]' -f $w.Elapsed.TotalSeconds, $ids.Count, ($sum.p/1MB), ($sum.w/1MB), ($sum.c/1MB), ($parts -join '; ')
}
if ($Samples -gt 1) { $c1 = Cpu $ids; 'CPU: {0:N3} s over {1:N0} s = {2:N3}% of one core' -f ($c1-$c0), $w.Elapsed.TotalSeconds, (100*($c1-$c0)/$w.Elapsed.TotalSeconds) }

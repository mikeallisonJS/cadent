# usage: run.ps1 -Data auto|cpu [-Exe cadent|cadent-speech] [-Clip 03] [-Env @{K='V'}]   starts the resident process on a scratch data directory and prints its pid
param([string]$Data = 'auto', [string]$Exe = 'cadent', [string]$Clip = '', [hashtable]$Env = @{}, [string]$Tag = 'run')
$S = if ($env:CADENT_SCRATCH) { $env:CADENT_SCRATCH } else { "$HOME\cadent-bench-scratch\rs-win" }; $T = "$S\target\release"
$dir = "$S\data-$Data"
if ($dir -notlike '*scratch*') { throw 'not a scratch data directory' }
$vars = @{ CADENT_DATA_DIR = $dir; CADENT_NO_TOASTS = '1' } + $Env
if ($Clip) { $vars.CADENT_FAKE_MIC = "$S\clips\$Clip.wav" }
foreach ($k in $vars.Keys) { Set-Item "env:$k" $vars[$k] }
$log = "$S\out\$Tag.log"; Remove-Item $log, "$dir\cadent-rs.log" -ErrorAction SilentlyContinue
$a = @{ FilePath = "$T\$Exe.exe"; RedirectStandardError = $log; PassThru = $true; WindowStyle = 'Hidden' }
if ($Exe -eq 'cadent-speech') { $a.ArgumentList = 'resident' }
$p = Start-Process @a
foreach ($k in $vars.Keys) { Remove-Item "env:$k" }
$p.Id

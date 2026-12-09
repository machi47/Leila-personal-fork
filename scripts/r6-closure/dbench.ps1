param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Label,
    [string]$Prefix = 'DARNER',
    [string]$SetList = '',
    [int]$ExitAfterWorldS = 240,
    [string]$Command = 'play',
    [int]$MaxS = 3600
)
# Bench run of a Leila-lineage runtime that kept upstream's harness (<PREFIX>_BENCH_CSV, _EXIT_AFTER_WORLD_S, _KEYS_FILE):
# the same save, menu input (drive.py) and frames.csv as our bench.ps1, so analyze.py reads it unchanged.
# Its home, cache and data live under D:\Dev\leila-bench\xdata\<prefix>; the game folder is only read.
# Matched settings: 3840x2160 output with the title's own upscaling (as our bench), no frame generation, no frame cap,
# ray tracing off, light estimate 0.8, Series X, the title's own quality.
$ErrorActionPreference = 'Continue'
$game = 'D:\Games\GTA6\GrandTheftAutoVI'
$p = $Prefix.ToUpperInvariant()
$x = "D:\Dev\leila-bench\xdata\$($p.ToLowerInvariant())"
$run = "D:\Dev\leila-bench\xruns\$Label"
New-Item -ItemType Directory -Force $run, "$x\home", "$x\cache", "$x\data", "$x\work" | Out-Null
foreach ($k in @([Environment]::GetEnvironmentVariables().Keys)) {
    if ($k -like 'LEILA_*' -or $k -like 'VICTORY_*' -or $k -like 'LARP_*' -or $k -like 'DARNER_*') { Remove-Item "env:$k" }
}
if (-not (Test-Path "$x\data\7952987A\saves")) {
    New-Item -ItemType Directory -Force "$x\data\7952987A" | Out-Null
    Copy-Item -Recurse 'D:\Dev\leila-bench\data\7952987A\saves', 'D:\Dev\leila-bench\data\7952987A\storage' "$x\data\7952987A\"
}
if (-not (Test-Path "$x\fidelityfx")) {
    New-Item -ItemType Directory -Force "$x\fidelityfx" | Out-Null
    Copy-Item 'C:\Users\machi\AppData\Local\Leila\engine\amd\*.dll' "$x\fidelityfx\"
}
Set-Item "env:$($p)_HOME" "$x\home"
Set-Item "env:$($p)_CACHE_DIR" "$x\cache"
Set-Item "env:$($p)_DATA_DIR" "$x\data"
Set-Item "env:$($p)_GAME_DIR" $game
Set-Item "env:$($p)_FIDELITYFX_DIR" "$x\fidelityfx"
$env:NO_COLOR = '1'
$work = "$x\work"
if ($Command -ne 'play') {
    $argv = switch ($Command) { 'shaders' { @('shaders') } 'warm' { @('warm') } default { @($Command) } }
    $q = Start-Process -FilePath $Exe -ArgumentList $argv -WorkingDirectory $work -NoNewWindow -PassThru `
        -RedirectStandardOutput "$run\stdout.log" -RedirectStandardError "$run\stderr.log"
    $null = $q.Handle
    if (-not $q.WaitForExit($MaxS * 1000)) { Stop-Process -Id $q.Id -Force; "killed after $MaxS s" }
    "exit $($q.ExitCode)"
    return
}
New-Item -ItemType File -Force "$run\keys.txt" | Out-Null
$set = @(
    "$($p)_BENCH_CSV=$run\frames.csv", "$($p)_EXIT_AFTER_WORLD_S=$ExitAfterWorldS", "$($p)_KEYS_FILE=$run\keys.txt",
    "$($p)_MENU_RT=off", "$($p)_RT_HARDWARE=0", "$($p)_HW_RT=0", "$($p)_AMBIENT=0.80", "$($p)_LOD_SCALE=1.000", "$($p)_SMALL_CULL=1.000",
    "$($p)_SAVE_CAPTURE=0", "$($p)_TITLE_WATCHDOG=0", "$($p)_MNK=1", "$($p)_AUTO_SWITCHES=0", "$($p)_PIPELINE_BOOK=1"
) + @($SetList.Split(';') | Where-Object { $_ })
$argv = @('play', "$game\game_scarlett_master.exe", '--res', '4k', '--dlss', 'off', '--fps', '1000')
foreach ($s in $set) { $argv += @('--set', $s) }
($argv -join ' ') | Set-Content "$run\args.txt"
$started = Get-Date
$q = Start-Process -FilePath $Exe -ArgumentList $argv -WorkingDirectory $work -NoNewWindow -PassThru `
    -RedirectStandardOutput "$run\stdout.log" -RedirectStandardError "$run\stderr.log"
$null = $q.Handle
$q.Id | Set-Content "$run\pid.txt"
$drive = Start-Process python -ArgumentList 'D:\Dev\leila-out\drive.py', $run -WindowStyle Hidden -PassThru
if (-not $q.WaitForExit($MaxS * 1000)) { Stop-Process -Id $q.Id -Force; "killed after $MaxS s" }
if (-not $drive.HasExited) { Stop-Process -Id $drive.Id -Force }
"exit $($q.ExitCode) after $([int]((Get-Date) - $started).TotalSeconds) s"

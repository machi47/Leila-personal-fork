param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Label,
    [string]$SetList = '',
    [int]$ExitAfterWorldS = 240,
    [string]$Keys = '',
    [switch]$Preload,
    [string]$Cache = 'D:\Dev\leila-bench\cache'
)
# Isolated Leila bench run: never touches the user's cache, saves or diagnostics.
$ErrorActionPreference = 'Continue'
$bench = 'D:\Dev\leila-bench'
$run = Join-Path $bench "runs\$Label"
New-Item -ItemType Directory -Force $run | Out-Null
$game = 'D:\Games\GTA6\GrandTheftAutoVI'
foreach ($k in @([Environment]::GetEnvironmentVariables().Keys)) {
    if ($k -like 'LEILA_*' -or $k -like 'VICTORY_*') { Remove-Item "env:$k" }
}
$env:LEILA_HOME = "$bench\home"
$env:LEILA_CACHE_DIR = $Cache
$env:LEILA_CACHE_DIR_PICKED = '1'
$env:LEILA_DATA_DIR = "$bench\data"
$env:LEILA_FIDELITYFX_DIR = 'C:\Users\machi\AppData\Local\Leila\engine\amd'
$env:LEILA_VIEW_START_REMAINDER = '0'
$env:NO_COLOR = '1'
$exeDir = Split-Path $Exe -Parent
if ($Preload) {
    $env:LEILA_STARTER = 'D:\Dev\Leila-personal-fork\engine\starter-pipelines.bin'
    $p = Start-Process -FilePath $Exe -ArgumentList @('preload', $game) -WorkingDirectory $exeDir -NoNewWindow -PassThru `
        -RedirectStandardOutput "$run\stdout.log" -RedirectStandardError "$run\stderr.log"
    $p.WaitForExit()
    "preload exit $($p.ExitCode)"
    return
}
$env:LEILA_BENCH_CSV = "$run\frames.csv"
$env:LEILA_EXIT_AFTER_WORLD_S = "$ExitAfterWorldS"
$env:LEILA_KEYS_FILE = "$run\keys.txt"
if ($Keys) { $env:LEILA_KEYS = $Keys }
New-Item -ItemType File -Force "$run\keys.txt" | Out-Null
$profile = @(
    'LEILA_LAUNCHER=1', 'LEILA_FIRST_START_PRELOAD=0', 'LEILA_FILL_TITLE=1',
    'LEILA_TEXTURE_DIRTY_MIPS=0', 'LEILA_TEXTURE_DIRTY_PARTS=0', 'LEILA_TEXTURE_SOURCE_SPANS=0',
    'LEILA_TEXTURE_LOCAL_MAPPING=0', 'LEILA_TEXTURE_SELECTIVE_UPLOADS=0', 'LEILA_TEXTURE_ROW_BANDS=0',
    'LEILA_FSR_ASYNC=0', 'LEILA_READBACK_JOIN=0', 'LEILA_DSTORAGE_LIVE_STAGING=0', 'LEILA_DSTORAGE_REPLAY=0',
    'LEILA_AMBIENT=0.80', 'LEILA_WATER_LIGHT=0', 'LEILA_LOD_SCALE=1.000', 'LEILA_SMALL_CULL=1.000',
    'LEILA_MOD_MENU=1', 'LEILA_RT_HARDWARE=0', 'LEILA_HW_RT=0', 'LEILA_MENU_RT=off', 'LEILA_BVH_BUILDER=0',
    'LEILA_VIEW_START_REMAINDER=0', 'LEILA_SIZE_FROM_TABLE=1', 'LEILA_SAVE_CAPTURE=0', 'LEILA_TITLE_WATCHDOG=0', 'LEILA_FULLSCREEN=1', 'LEILA_MNK=1', 'LEILA_MOUSE_CAPTURE=1', 'LEILA_IME_ENGLISH=1', 'LEILA_D3D12_DRED=crumbs'
)
# NOFG in the set list: frame generation off (rendered-FPS acceptance), as the launcher does.
$noFg = @($SetList.Split(';') | Where-Object { $_ -eq 'NOFG' }).Count -gt 0
$argv = @('play', "$game\game_scarlett_master.exe", '--res', '4k', '--dlss', 'off', '--fg-type', 'fsr4')
if (-not $noFg) { $argv += @('--framegen', '2') }
$argv += @('--fps', '1000')
$Set = @($SetList.Split(';') | Where-Object { $_ -and $_ -ne 'NOFG' }) + @("LEILA_BENCH_CSV=$run\frames.csv", "LEILA_EXIT_AFTER_WORLD_S=$ExitAfterWorldS", "LEILA_KEYS_FILE=$run\keys.txt", "LEILA_MOUSE_CAPTURE=0")
foreach ($s in ($profile + $Set)) { $argv += @('--set', $s) }
($argv -join ' ') | Set-Content "$run\args.txt"
$started = Get-Date
$p = Start-Process -FilePath $Exe -ArgumentList $argv -WorkingDirectory $exeDir -NoNewWindow -PassThru `
    -RedirectStandardOutput "$run\stdout.log" -RedirectStandardError "$run\stderr.log"
$p.Id | Set-Content "$run\pid.txt"
$drive = Start-Process python -ArgumentList 'D:\Dev\leila-out\drive.py', $run -WindowStyle Hidden -PassThru
$p.WaitForExit()
if (-not $drive.HasExited) { Stop-Process -Id $drive.Id -Force }
"exit $($p.ExitCode) after $([int]((Get-Date) - $started).TotalSeconds) s"




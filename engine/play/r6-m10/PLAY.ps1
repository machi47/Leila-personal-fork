# Play GTA VI on our runtime, r6-m10-prod (engine 7351af5, tree 55802cef, leila.exe sha256 a8ee162a...).
# The best measured configuration: the title's 1440p scene through its FidelityFX path, FSR 4 to 3840x2160,
# FSR 4 frame generation on (2x). Rendered: ~29.6 FPS in the opening drive (p129); frame generation doubles the
# displayed rate. Ray tracing is off, as in every measurement so far.
# Everything this package writes stays in this folder: its own shader cache, data (saves) and home.
# Your installed runtime, its cache and its data are not touched.
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$game = 'D:\Games\GTA6\GrandTheftAutoVI\game_scarlett_master.exe'
foreach ($k in @([Environment]::GetEnvironmentVariables().Keys)) {
    if ($k -like 'LEILA_*' -or $k -like 'VICTORY_*') { Remove-Item "env:$k" }
}
$env:LEILA_HOME = Join-Path $here 'home'
$env:LEILA_CACHE_DIR = Join-Path $here 'cache'
$env:LEILA_CACHE_DIR_PICKED = '1'
$env:LEILA_DATA_DIR = Join-Path $here 'data'
$env:LEILA_FIDELITYFX_DIR = Join-Path $env:LOCALAPPDATA 'Leila\engine\amd'
$env:LEILA_VIEW_START_REMAINDER = '0'
$sets = @(
    'LEILA_LAUNCHER=1', 'LEILA_FIRST_START_PRELOAD=0', 'LEILA_FILL_TITLE=1',
    'LEILA_TEXTURE_DIRTY_MIPS=0', 'LEILA_TEXTURE_DIRTY_PARTS=0', 'LEILA_TEXTURE_SOURCE_SPANS=0',
    'LEILA_TEXTURE_LOCAL_MAPPING=0', 'LEILA_TEXTURE_SELECTIVE_UPLOADS=0', 'LEILA_TEXTURE_ROW_BANDS=0',
    'LEILA_FSR_ASYNC=0', 'LEILA_READBACK_JOIN=0', 'LEILA_DSTORAGE_LIVE_STAGING=0', 'LEILA_DSTORAGE_REPLAY=0',
    'LEILA_AMBIENT=0.80', 'LEILA_WATER_LIGHT=0', 'LEILA_LOD_SCALE=1.000', 'LEILA_SMALL_CULL=1.000',
    'LEILA_MOD_MENU=1', 'LEILA_RT_HARDWARE=0', 'LEILA_HW_RT=0', 'LEILA_MENU_RT=off', 'LEILA_BVH_BUILDER=0',
    'LEILA_VIEW_START_REMAINDER=0', 'LEILA_SIZE_FROM_TABLE=1', 'LEILA_SAVE_CAPTURE=0',
    'LEILA_FULLSCREEN=1', 'LEILA_MNK=1', 'LEILA_MOUSE_CAPTURE=1', 'LEILA_IME_ENGLISH=1',
    'LEILA_D3D12_DRED=crumbs', 'LEILA_INDIRECT_DIRECT=0'
)
$argv = @('play', $game, '--res', '4k', '--dlss', 'off', '--fg-type', 'fsr4', '--framegen', '2', '--fps', '1000')
foreach ($s in $sets) { $argv += @('--set', $s) }
$logs = Join-Path $here 'logs'
New-Item -ItemType Directory -Force $logs | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$p = Start-Process -FilePath (Join-Path $here 'leila.exe') -ArgumentList $argv -WorkingDirectory $here -NoNewWindow -PassThru `
    -RedirectStandardOutput (Join-Path $logs "$stamp-stdout.log") -RedirectStandardError (Join-Path $logs "$stamp-stderr.log")
$p.WaitForExit()
"exit $($p.ExitCode)"

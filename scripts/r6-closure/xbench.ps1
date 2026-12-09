param(
    [Parameter(Mandatory = $true)][ValidateSet('revictory', 'larp', 'darner')][string]$Runtime,
    [Parameter(Mandatory = $true)][string]$Label,
    [ValidateSet('matched', 'fastest')][string]$Config = 'matched',
    [int]$ExitAfterHeavyS = 240,
    [int]$MaxS = 3600,
    [string]$Command = 'play'
)
# Isolated bench run of another GTA VI runtime: its caches, saves and logs live under
# D:\Dev\leila-bench\xdata\<runtime>; the game folder is only read. Frames come from PresentMon
# (any process), input and "heavy rendering" from xdrive.py (SendInput + ADL gfx activity).
# matched: 3840x2160 output, FSR 4 quality (2560x1440 in), no frame generation, no frame cap, ray tracing
#          off, the title's own quality (no PC quality cuts), Series X.
# fastest: the runtime's own recommended defaults (whatever it ships), uncapped where it allows.
$ErrorActionPreference = 'Continue'
$game = 'D:\Games\GTA6\GrandTheftAutoVI'
$bin = 'D:\Dev\leila-bench\external\bin'
$xdata = "D:\Dev\leila-bench\xdata\$Runtime"
$run = "D:\Dev\leila-bench\xruns\$Label"
New-Item -ItemType Directory -Force $run, $xdata | Out-Null
foreach ($k in @([Environment]::GetEnvironmentVariables().Keys)) {
    if ($k -like 'LEILA_*' -or $k -like 'VICTORY_*' -or $k -like 'LARP_*' -or $k -like 'DARNER_*') { Remove-Item "env:$k" }
}
$set = [ordered]@{}
$selfDriven = $false
switch ($Runtime) {
    'revictory' {
        $exe = "$bin\revictory-0.9.0\victory.exe"
        $procName = 'victory.exe'
        # scripts\play.ps1 (v0.9.0) defaults on an AMD card: -Fast -Stream -SoftPages -GpuOpt (+ -PcQuality unless matched).
        $set.VICTORY_TEXTURE_NO_WAIT = '1'; $set.VICTORY_RELAY_COPY = '1'; $set.VICTORY_AMBIENT = '0.8'
        $set.VICTORY_THIN = '1'; $set.VICTORY_JOIN_PARTS = '8'; $set.VICTORY_UPLOAD_AHEAD = '1'
        $set.VICTORY_PORT_GUARD = '1'; $set.VICTORY_PORT_JOURNAL = '1'; $set.VICTORY_PORT_DESCRIPTORS = '1'; $set.VICTORY_PORT_CONSTANTS = '1'
        $set.VICTORY_CARD_BUFFERS_MIN_KB = '1024'; $set.VICTORY_UP_QUEUE = '1'; $set.VICTORY_JOIN_BARRIERS = '1'; $set.VICTORY_WIDE_SPIN = '200'
        $set.VICTORY_PLACED_ORDER = '1'; $set.VICTORY_GPU_ONLY = '1'; $set.VICTORY_ASYNC_ALIAS = '1'
        $set.VICTORY_PIPELINE_WAIT_MS = '5'; $set.VICTORY_PIPELINE_BOOK = '1'; $set.VICTORY_PICKED_WRITES = '2'
        $set.VICTORY_PRECISE_BARRIERS = '1'; $set.VICTORY_TITLE_CBV_ALIGN = '256'; $set.VICTORY_TITLE_RING_PAGES = '64'
        $set.VICTORY_TITLE_PUMP_RETIRE = '1'; $set.VICTORY_TITLE_PUMP_POLL = '1'; $set.VICTORY_TITLE_PUMP_WAIT_US = '1500'
        $set.VICTORY_TITLE_POLL_MID = '1'; $set.VICTORY_SEND_STAGE = '1'; $set.VICTORY_TITLE_SUBMIT_MERGE = '1'
        $set.VICTORY_INDIRECT_BATCH_WIDE = '1'; $set.VICTORY_CLAMP_SCAN = '1'; $set.VICTORY_JOIN_SEND = '1'
        $set.VICTORY_TITLE_STREAM_RING = '32'; $set.VICTORY_TITLE_TEX_JOB_CAPS = '2'
        $set.VICTORY_SOFT_PAGES = '1'; $set.VICTORY_SOFT_TITLE_MAPS = '2'; $set.VICTORY_SOFT_WRITE_PAGES = '1'
        $set.VICTORY_JOIN_BARRIERS_MORE = '1'; $set.VICTORY_JOIN_CLAMP_BARRIERS = '1'; $set.VICTORY_TARGET_BARRIERS = '1'
        $set.VICTORY_CARD_BUFFERS_MIN_KB = '256'; $set.VICTORY_LEGACY_MUL = 'data'; $set.VICTORY_SUBMIT_PREP = 'full'
        $set.VICTORY_PORT_CBV = '1'; $set.VICTORY_WINDOWS_BAR_MB = '1024'; $set.VICTORY_SHADER_OPT = '255'
        $set.VICTORY_FAST_MATH = '1'; $set.VICTORY_NATIVE_FP16 = '1'; $set.VICTORY_MESH_SPLIT = '0'
        $set.VICTORY_JOIN_BORROW = '1'; $set.VICTORY_RECOMP = '2'; $set.VICTORY_RT_PRESET = 'nort'
        $set.VICTORY_NVIDIA = '0'; $set.VICTORY_DLSS = '0'; $set.VICTORY_DLSS_FRAMEGEN = '0'; $set.VICTORY_FSR_FRAMEGEN = '0'
        $set.VICTORY_KBM_GTA = '1'; $set.VICTORY_BORDERLESS = '1'
        $set.VICTORY_FRAME_INTERVAL_MS = '0'
        $set.VICTORY_CACHE_DIR = "$xdata\cache"; $set.VICTORY_DATA_DIR = "$xdata\data"; $set.VICTORY_GAME_DIR = $game
        $set.VICTORY_LOG_FILE = "$run\play.log"
        # The same AMD-signed FidelityFX 2.3 loader / FSR 4.1.2 upscaler our bench loads (a copy, read only).
        $set.VICTORY_FIDELITYFX_DIR = "$xdata\fidelityfx"
        # Its own scripted run (gamepad state injected inside the runtime: no window focus, no input to other windows).
        $set.VICTORY_BENCH = "D:\Dev\leila-bench\xdata\revictory\bench-matched.toml"
        $selfDriven = $true
        if ($Config -eq 'matched') {
            $set.VICTORY_FSR_4K = 'quality'; $set.VICTORY_FSR_VERSION = '4'; $set.VICTORY_OUTPUT = '3840x2160'
        } else {
            $set.VICTORY_TITLE_QUALITY = 'directionalShadowQuality=1,localShadowQuality=1,volumetricsQuality=2,volumetricsRaymarchQuality=0,waterQuality=2,decalQuality=1,computeScratchQuality=1'
            $set.VICTORY_SMALL_CULL = '1.35'; $set.VICTORY_LOD_SCALE = '0.85'
        }
        $argv = switch ($Command) {
            'shaders' { @('shaders') }
            'warm' { @('warm', '--used') }
            'warmall' { @('warm') }
            default { @('run', "$game\game_scarlett_master.exe", '--execute') }
        }
    }
    default { throw "no profile yet for $Runtime" }
}
foreach ($k in $set.Keys) { Set-Item "env:$k" $set[$k] }
($set.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) + @("$exe $($argv -join ' ')") | Set-Content "$run\args.txt"
$work = "$xdata\work"
New-Item -ItemType Directory -Force $work | Out-Null
$started = Get-Date
if ($Command -ne 'play') {
    $p = Start-Process -FilePath $exe -ArgumentList $argv -WorkingDirectory $work -NoNewWindow -PassThru `
        -RedirectStandardOutput "$run\stdout.log" -RedirectStandardError "$run\stderr.log"
    $null = $p.Handle
    if (-not $p.WaitForExit($MaxS * 1000)) { Stop-Process -Id $p.Id -Force; "killed after $MaxS s" }
    "exit $($p.ExitCode) after $([int]((Get-Date) - $started).TotalSeconds) s"
    return
}
$pm = Start-Process -FilePath 'D:\Dev\tools\presentmon\PresentMon-2.6.1-x64.exe' -ArgumentList @(
    '--process_name', $procName, '--output_file', "$run\presents.csv", '--v1_metrics', '--date_time',
    '--no_console_stats', '--stop_existing_session', '--session_name', 'xbench', '--terminate_on_proc_exit'
) -WindowStyle Hidden -PassThru
Start-Sleep -Seconds 2
$p = Start-Process -FilePath $exe -ArgumentList $argv -WorkingDirectory $work -PassThru `
    -RedirectStandardOutput "$run\stdout.log" -RedirectStandardError "$run\stderr.log"
$null = $p.Handle
$p.Id | Set-Content "$run\pid.txt"
if ($selfDriven) {
    $drive = Start-Process python -ArgumentList 'D:\Dev\leila-out\gpuclock.py', "$run\clock.csv", '250' -WindowStyle Hidden -PassThru
    $heavyAt = $started
    $ExitAfterHeavyS = $MaxS
} else {
    $drive = Start-Process python -ArgumentList 'D:\Dev\leila-out\xdrive.py', $run, $p.Id -WindowStyle Hidden -PassThru
    $heavyAt = $null
}
while (-not $p.HasExited) {
    Start-Sleep -Seconds 2
    if (-not $heavyAt -and (Test-Path "$run\drive.log") -and (Select-String -Path "$run\drive.log" -Pattern 'heavy rendering seen' -Quiet)) { $heavyAt = Get-Date }
    if ($heavyAt -and ((Get-Date) - $heavyAt).TotalSeconds -ge $ExitAfterHeavyS) { break }
    if (((Get-Date) - $started).TotalSeconds -ge $MaxS) { break }
}
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
$p.WaitForExit(30000) | Out-Null
if (-not $pm.WaitForExit(30000)) { Stop-Process -Id $pm.Id -Force }
if (-not $drive.HasExited) { Stop-Process -Id $drive.Id -Force }
"exit $($p.ExitCode) after $([int]((Get-Date) - $started).TotalSeconds) s; heavy at $(if ($heavyAt) { [int]($heavyAt - $started).TotalSeconds } else { 'never' }) s"

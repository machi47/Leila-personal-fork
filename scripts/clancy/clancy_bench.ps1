param(
    [Parameter(Mandatory = $true)][string]$Label,
    [int]$WorldS = 240,
    [int]$MaxS = 4200,
    [int]$NoWorldS = 240,
    [int]$GpaAt = 0,
    [int]$GpaEvery = 20,
    [int]$GpaCount = 4,
    [switch]$Capture,
    [int]$ShotFrom = 5,
    [int]$ShotEvery = 30,
    [int]$ShotDenseUntil = 0,
    [string]$Script = 'D:\Dev\leila-out\clancy_input.txt',
    [string]$SetList = '',
    [string]$Exe = 'D:\Dev\clancy\1.7.6\bin\clancy.exe'
)
# Isolated Clancy 1.7.6 reference run (issue #10): own data/cache dirs with a copied save, direct clancy.exe
# (no launcher), native 3840x2160 internal via FSR native, frame generation off, pad script input (no mouse capture).
# The game folder is listed before and after; the run says whether any file there changed.
$ErrorActionPreference = 'Continue'
$root = 'D:\Dev\clancy-bench'
$run = Join-Path $root "runs\$Label"
New-Item -ItemType Directory -Force $run | Out-Null
$game = 'D:\Games\GTA6\GrandTheftAutoVI'
function Get-GameList { Get-ChildItem -Recurse -File $game | ForEach-Object { "$($_.FullName)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)" } }
Get-GameList | Set-Content "$run\game-before.txt"
foreach ($k in @([Environment]::GetEnvironmentVariables().Keys)) {
    if ($k -like 'CLANCY_*' -or $k -like 'LEILA_*' -or $k -like 'VKD3D_*' -or $k -like 'VICTORY_*') { Remove-Item "env:$k" }
}
$env:CLANCY_DATA_DIR = "$root\data"
$env:CLANCY_CACHE_DIR = "$root\cache"
$env:CLANCY_RESOLUTION = '3840x2160'
$env:CLANCY_DISPLAY_SIZE = '3840x2160'
$env:CLANCY_UPSCALER = 'fsr'
$env:CLANCY_UPSCALER_SCALE = 'native'
$env:CLANCY_FRAME_GENERATION = 'off'
$env:CLANCY_XESS_FG = '0'
$env:CLANCY_FRAME_RATE = '1000'
$env:CLANCY_METRICS = "$run\metrics.csv"
$env:CLANCY_CARD_TIMES = '1'
$env:CLANCY_CARD_TIMES_CSV = "$run\card-times.csv"
$env:CLANCY_CONTROLS = 'pad'
$env:CLANCY_SKIP_INTRO = '1'
$env:CLANCY_INPUT_SCRIPT = $Script
# Screenshots on demand only: CLANCY_CAPTURE saves the next presented frame when a file named `now` appears in the folder.
foreach ($kv in ($SetList.Split(';') | Where-Object { $_ })) { $k, $v = $kv.Split('=', 2); Set-Item -Path "env:$k" -Value $v }
if ($GpaAt -gt 0) { $env:CLANCY_GPA_TRIGGER = "$run\gpa-trigger"; $env:CLANCY_GPA_OUT = "$run\gpa.csv"; $gpaNext = $GpaAt; $gpaLeft = $GpaCount }
if ($Capture) { New-Item -ItemType Directory -Force "$run\shots" | Out-Null; $env:CLANCY_CAPTURE = "$run\shots" }
Get-ChildItem env: | Where-Object { $_.Name -like 'CLANCY_*' } | ForEach-Object { "$($_.Name)=$($_.Value)" } | Set-Content "$run\env.txt"
$exe = $Exe
$started = Get-Date
$p = Start-Process -FilePath $exe -ArgumentList @('run', "`"$game\game_scarlett_master.exe`"", '--execute', '--console', 'series-x') `
    -WorkingDirectory (Split-Path $exe) -NoNewWindow -PassThru -RedirectStandardOutput "$run\stdout.log" -RedirectStandardError "$run\stderr.log"
$p.Id | Set-Content "$run\pid.txt"
$world = $null
$worldMs = $null
$nextShot = $ShotFrom
$cardStamp = $null
$cardCsv = $env:CLANCY_CARD_TIMES_CSV
$tick = 0
while (-not $p.HasExited) {
    Start-Sleep -Seconds 1
    $tick++
    $nowMs = $null
    if (Test-Path "$run\metrics.csv") {
        $head = (Get-Content "$run\metrics.csv" -TotalCount 1).Split(',')
        $i = [array]::IndexOf($head, 'draws')
        $ti = [array]::IndexOf($head, 'time_ms')
        $last = (Get-Content "$run\metrics.csv" -Tail 1).Split(',')
        if ($ti -ge 0 -and $last.Count -gt $ti) { $nowMs = [double]$last[$ti] }
        if (-not $world -and $i -ge 0 -and ($tick % 5) -eq 0) {
            $tail = Get-Content "$run\metrics.csv" -Tail 30
            $n = @($tail | Where-Object { $c = $_.Split(','); $c.Count -gt $i -and [double]$c[$i] -ge 500 }).Count
            if ($n -ge 20) {
                $world = Get-Date
                # The metrics' own world frame (the first of 500+ draws), as clancy_analyze.py --world takes it:
                # the run stops WorldS seconds after it on the metrics clock, not after this poll noticed it.
                # (shared read: the runtime holds the file open for writing; File.ReadLines refuses it)
                $fs = [System.IO.File]::Open("$run\metrics.csv", 'Open', 'Read', 'ReadWrite')
                $sr = New-Object System.IO.StreamReader($fs)
                while ($null -ne ($line = $sr.ReadLine())) {
                    $c = $line.Split(',')
                    if ($c.Count -gt $i -and $c[$i] -match '^[0-9.]+$' -and [double]$c[$i] -ge 500) { $worldMs = [double]$c[$ti]; break }
                }
                $sr.Close()
                if ($null -eq $worldMs) { 'world frame not found in the metrics: stopping by the poll instead' | Add-Content "$run\bench.log"; $worldMs = $nowMs - 1000 * ((Get-Date) - $world).TotalSeconds }
                "world at $([int]($world - $started).TotalSeconds) s (metrics world frame at $([int]($worldMs / 1000)) s)" | Add-Content "$run\bench.log"
            }
        }
    }
    # Each card-time report rewrites the CSV with every kind over the frames since the last one (~5 s): kept
    # under card-times\<metrics ms>.csv, for card times over the same window as the frame rate.
    if ($cardCsv -and (Test-Path $cardCsv) -and $nowMs) {
        $stamp = (Get-Item $cardCsv).LastWriteTimeUtc
        if ($stamp -ne $cardStamp) {
            $cardStamp = $stamp
            New-Item -ItemType Directory -Force "$run\card-times" | Out-Null
            Copy-Item $cardCsv "$run\card-times\$([int64]$nowMs).csv"
        }
    }
    if ($GpaAt -gt 0 -and $world -and $gpaLeft -gt 0) {
        $gat = [int]((Get-Date) - $world).TotalSeconds
        if ($gat -ge $gpaNext) { New-Item -ItemType File -Force "$run\gpa-trigger" | Out-Null; "GPA sample asked at world+$gat s" | Add-Content "$run\bench.log"; $gpaNext += $GpaEvery; $gpaLeft -= 1 }
    }
    if ($Capture -and $world) {
        $at = [int]((Get-Date) - $world).TotalSeconds
        if ($at -ge $nextShot) { New-Item -ItemType File -Force "$run\shots\now" | Out-Null; "shot asked at world+$at s" | Add-Content "$run\bench.log"; $nextShot += $(if ($nextShot -lt $ShotDenseUntil) { 1 } else { $ShotEvery }) }
        elseif (Test-Path "$run\shots\now") { Remove-Item -Force "$run\shots\now" }
    }
    if ($worldMs -and $nowMs -and ($nowMs - $worldMs) -ge 1000 * $WorldS) { 'stopping after world time (metrics clock)' | Add-Content "$run\bench.log"; Stop-Process -Id $p.Id -Force; break }
    if ($null -eq $worldMs -and ((Get-Date) - $started).TotalSeconds -ge $NoWorldS) { "no world after $NoWorldS s: stopping (stuck loading)" | Add-Content "$run\bench.log"; Stop-Process -Id $p.Id -Force; break }
    if (((Get-Date) - $started).TotalSeconds -ge $MaxS) { 'stopping at the time limit' | Add-Content "$run\bench.log"; Stop-Process -Id $p.Id -Force; break }
}
Start-Sleep -Seconds 3
Get-GameList | Set-Content "$run\game-after.txt"
$changed = Compare-Object (Get-Content "$run\game-before.txt") (Get-Content "$run\game-after.txt")
if ($changed) { "GAME FILES CHANGED:"; $changed | Format-Table -AutoSize | Out-String -Width 400 } else { 'game files unchanged' }
"exit after $([int]((Get-Date) - $started).TotalSeconds) s"

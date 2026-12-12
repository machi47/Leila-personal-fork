# A/B bench pairs: clancy_ab.ps1 -A <exe> -B <exe> -Labels n1,n2,... (A then B alternating) [-SetList ...]
# Each binary is copied over D:\Dev\clancy\r6\bin\clancy.exe before its run (same folder, same shader files).
param(
    [Parameter(Mandatory = $true)][string]$A,
    [Parameter(Mandatory = $true)][string]$B,
    [Parameter(Mandatory = $true)][string[]]$Labels,
    [string]$SetList = 'CLANCY_CARD_TIMES=1',
    [int]$WorldS = 170
)
$bin = 'D:\Dev\clancy\r6\bin\clancy.exe'
for ($k = 0; $k -lt $Labels.Count; $k++) {
    if (Get-Process clancy, game_scarlett_master -ErrorAction SilentlyContinue) { "$($Labels[$k]): game running, stopped the series"; break }
    $exe = if ($k % 2 -eq 0) { $A } else { $B }
    Copy-Item $exe $bin -Force
    & D:\Dev\leila-out\clancy_bench.ps1 -Label $Labels[$k] -WorldS $WorldS -MaxS 1500 -SetList $SetList -Exe $bin | Select-Object -Last 1
    "$($Labels[$k]) done with $exe"
    $rd = "D:\Dev\clancy-bench\runs\$($Labels[$k])"
    if (-not (Select-String -Path "$rd\bench.log" -Pattern 'world at' -Quiet -ErrorAction SilentlyContinue) -or (Select-String -Path "$rd\stderr.log" -Pattern 'device removed' -Quiet -ErrorAction SilentlyContinue)) {
        "$($Labels[$k]): no world or the device was removed: stopped the series"; break
    }
}
Copy-Item $B $bin -Force

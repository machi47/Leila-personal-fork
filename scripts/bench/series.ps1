param([Parameter(Mandatory = $true)][string]$Plan, [int]$ExitAfterWorldS = 150)
# Plan lines: label|exe|SET1;SET2|cache-dir   (run one after another, each analyzed)
$ErrorActionPreference = 'Continue'
foreach ($line in Get-Content $Plan) {
    if (-not $line.Trim() -or $line.StartsWith('#')) { continue }
    $label, $exe, $sets, $cache = $line.Split('|')
    if (-not $cache) { $cache = 'D:\Dev\leila-bench\cache' }
    "=== $label $(Get-Date -Format HH:mm:ss)"
    & powershell -NoProfile -ExecutionPolicy Bypass -File D:\Dev\leila-out\bench.ps1 -Exe $exe -Label $label -SetList "$sets" -ExitAfterWorldS $ExitAfterWorldS -Cache $cache
    & python D:\Dev\leila-out\analyze.py "D:\Dev\leila-bench\runs\$label" --gameplay
    Start-Sleep -Seconds 5
}

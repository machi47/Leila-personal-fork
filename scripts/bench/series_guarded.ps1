param([Parameter(Mandatory = $true)][string]$Plan, [int]$ExitAfterWorldS = 240, [double]$FloorGB = 4.0, [string]$Log = '')
# Runs series.ps1 and watches free physical memory while it runs. If free RAM falls below the floor, the bench
# game (a leila.exe started from D:\Dev\leila-out, never the installed runtime) is stopped so the machine keeps
# headroom; the series then goes on with its next line. One line of memory per 10 s goes to the log.
if (-not $Log) { $Log = [IO.Path]::ChangeExtension($Plan, '.mem.log') }
$series = Start-Process -FilePath powershell -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'D:\Dev\leila-out\series.ps1', '-Plan', $Plan, '-ExitAfterWorldS', $ExitAfterWorldS) -PassThru -NoNewWindow
$low = 1e9
$tick = 0
while (-not $series.HasExited) {
    Start-Sleep -Seconds 2
    $os = Get-CimInstance Win32_OperatingSystem
    $free = $os.FreePhysicalMemory / 1MB
    $low = [Math]::Min($low, $free)
    $game = Get-Process -Name leila -ErrorAction SilentlyContinue | Where-Object { $_.Path -like 'D:\Dev\leila-out\*' }
    $ws = ($game | Measure-Object -Property WorkingSet64 -Sum).Sum / 1GB
    $commit = ($game | Measure-Object -Property PagedMemorySize64 -Sum).Sum / 1GB
    if ($tick % 5 -eq 0) {
        "{0:HH:mm:ss} free {1:N1} GB  game working set {2:N1} GB  commit {3:N1} GB" -f (Get-Date), $free, $ws, $commit | Add-Content $Log
    }
    $tick++
    if ($free -lt $FloorGB -and $game) {
        "{0:HH:mm:ss} free RAM {1:N1} GB below {2} GB: stopping the bench game" -f (Get-Date), $free, $FloorGB | Add-Content $Log
        $game | Stop-Process -Force
    }
}
"{0:HH:mm:ss} series done, exit {1}; lowest free RAM {2:N1} GB" -f (Get-Date), $series.ExitCode, $low | Add-Content $Log

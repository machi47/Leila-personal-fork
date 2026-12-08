param([string]$Only, [string]$Counters = 'GPUTime,FetchSize', [string]$Tag = 'only')
Set-Location D:\Dev\leila-bench\replay
$env:GPA_DLL = 'D:\Dev\tools\gpa-4.4.1.3\GPUPerfAPI-4.4.1.3\4_4\bin\GPUPerfAPIDX12-x64.dll'
$env:LEILA_REPLAY_COUNTERS = $Counters
$env:LEILA_REPLAY_COUNTERS_SAMPLE = 'works'
Remove-Item Env:LEILA_REPLAY_COUNTERS_PER_LIST, Env:LEILA_REPLAY_COUNTERS_LISTS, Env:LEILA_REPLAY_REBUILD -ErrorAction SilentlyContinue
$env:LEILA_REPLAY_COUNTERS_OUT = "D:\Dev\leila-bench\replay\counters_$Tag.csv"
& D:\Dev\leila-out\r6-m5-diag\leila.exe replay 'D:\Dev\leila-bench\rec\f111\capture-1' --shaders 'D:\Dev\leila-bench\replay\rtA' --no-restore --skip-shader 6697dff15287e544 --timing detailed --top 100000 --only $Only *> "counters_$Tag.txt"
$t = (Get-Content "counters_$Tag.txt") -replace '\x1b\[[0-9;]*m', ''
"only $Only : exit $LASTEXITCODE written=$(@($t | Select-String 'counters written').Count) failed=$(@($t | Select-String 'failed to close|suspended').Count)"

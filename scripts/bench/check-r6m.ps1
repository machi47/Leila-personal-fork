param([string]$Log = 'D:\Dev\leila-out\check-r6m.log', [string]$Args2 = 'check --release --locked -p leila-gpu --lib --tests')
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
cmd /c "`"$vcvars`" >nul && set" | ForEach-Object { if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($matches[1], $matches[2]) } }
$env:PATH = ($env:PATH -split ';' | Where-Object { $_ -notmatch 'mingw|ndk|LLVM|devkitpro' }) -join ';'
$env:CARGO_BUILD_JOBS = "12"; $env:CC = 'cl.exe'; $env:CXX = 'cl.exe'; $env:AR = 'lib.exe'; $env:CARGO_TARGET_DIR = 'D:\Dev\leila-target-tests'
Set-Location D:\Dev\leila-r6m
$env:CARGO_BUILD_JOBS = "12"
cmd /c "cargo $Args2 > $Log 2>&1"
Get-Content $Log | Select-String -Pattern '^(error|warning: unused)|^test result|FAILED|panicked' -Context 0,6 | Select-Object -First 40 | ForEach-Object { $_.ToString() }

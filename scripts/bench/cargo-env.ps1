# Run a cargo command in the MSVC environment: cargo-env.ps1 SRC TARGET args...
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
cmd /c "`"$vcvars`" >nul && set" | ForEach-Object { if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($matches[1], $matches[2]) } }
$env:PATH = ($env:PATH -split ';' | Where-Object { $_ -notmatch 'mingw|ndk|LLVM|devkitpro' }) -join ';'
$env:CC = 'cl.exe'; $env:CXX = 'cl.exe'; $env:AR = 'lib.exe'
$env:CARGO_TARGET_DIR = $args[1]
Set-Location $args[0]
$rest = $args[2..($args.Length-1)]
& cargo @rest 2>&1 | ForEach-Object { "$_" }

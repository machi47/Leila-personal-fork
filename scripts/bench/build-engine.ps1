$ErrorActionPreference = 'Continue'
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
cmd /c "`"$vcvars`" >nul && set" | ForEach-Object { if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($matches[1], $matches[2]) } }
$env:PATH = ($env:PATH -split ';' | Where-Object { $_ -notmatch 'mingw|ndk|LLVM|devkitpro' }) -join ';'
$env:CC = 'cl.exe'; $env:CXX = 'cl.exe'; $env:AR = 'lib.exe'
$src = if ($env:LEILA_SRC) { $env:LEILA_SRC } else { 'D:\Dev\leila-engine' }
$cargoHome = Join-Path $env:USERPROFILE '.cargo'; $rustupHome = Join-Path $env:USERPROFILE '.rustup'
$env:RUSTFLAGS = "--remap-path-prefix=$cargoHome=cargo --remap-path-prefix=$rustupHome=rustup --remap-path-prefix=$src=leila -C link-arg=/PDBALTPATH:%_PDB%"
$target = if ($env:LEILA_TARGET) { $env:LEILA_TARGET } else { 'D:\Dev\leila-target' }
$env:CARGO_TARGET_DIR = $target
$tree = (git -C $src rev-parse 'HEAD^{tree}').Trim()
$env:LEILA_BUILD_NAME = "engine-$($tree.Substring(0,12))"
$env:LEILA_PREPARED_SOURCE = $src
Set-Location $src
$sw = [Diagnostics.Stopwatch]::StartNew()
$features = if ($env:LEILA_FEATURES) { @('--features', $env:LEILA_FEATURES) } else { @() }
cargo build --release --locked -p leila -j 14 @features 2>&1 | ForEach-Object { "$_" }
if ($LASTEXITCODE -ne 0) { throw "build failed $LASTEXITCODE" }
"BUILD_SECONDS=$($sw.Elapsed.TotalSeconds)"
$out = "D:\Dev\leila-out\$($args[0])"
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item "$target\release\leila.exe" "$out\leila.exe" -Force
Copy-Item "$target\release\leila.pdb" "$out\leila.pdb" -Force -ErrorAction SilentlyContinue
"TREE=$tree"; (Get-FileHash "$out\leila.exe").Hash


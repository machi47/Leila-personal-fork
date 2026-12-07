#Requires -Version 5.1
[CmdletBinding()]
param([string]$PreparedSourceDirectory)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$buildTimer = [Diagnostics.Stopwatch]::StartNew()
if ($env:OS -ne 'Windows_NT') { throw 'Build this launcher on Windows with Visual Studio C++ Build Tools, Rust, Git and Node.js installed.' }
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$manifest = Get-Content -LiteralPath (Join-Path $root 'performance-provenance.json') -Raw | ConvertFrom-Json
foreach ($name in @('git', 'cargo', 'rustup', 'npm', 'python')) {
    if (-not (Get-Command $name -ErrorAction SilentlyContinue)) { throw "Missing build prerequisite: $name." }
}

# The launcher embeds its runtime. Validate the exact source recipe before
# invoking the existing full launcher build, so an older CLI cannot be packaged
# accidentally and an unlisted patch cannot silently enter this candidate.
$patches = @($manifest.baselinePatches) + @($manifest.performancePatches)
$expected = @($patches | ForEach-Object { [IO.Path]::GetFileName([string]$_.path) })
$actual = @(Get-ChildItem -LiteralPath (Join-Path $root 'engine/patches') -Filter '*.patch' | Sort-Object Name | ForEach-Object { $_.Name })
if (($expected -join "`n") -cne ($actual -join "`n")) { throw 'The ordered patch files do not match performance-provenance.json.' }
foreach ($patch in $patches) {
    $file = Join-Path $root ([string]$patch.path)
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ine [string]$patch.sha256) {
        throw "Source patch hash mismatch: $($patch.path)."
    }
}

$saved = @{}
foreach ($key in @('RUSTUP_TOOLCHAIN', 'RUSTFLAGS', 'CARGO_TARGET_DIR', 'LEILA_BUILD_NAME', 'LEILA_PREPARED_SOURCE')) {
    $saved[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}
try {
    $toolchainTimer = [Diagnostics.Stopwatch]::StartNew()
    $installed = @(& rustup toolchain list)
    if ($LASTEXITCODE -ne 0) { throw 'Could not read installed Rust toolchains.' }
    if (-not ($installed -match '^1\.98\.1(?:-[^\s]+)?(?:\s|$)')) {
        & rustup toolchain install 1.98.1 --profile minimal
        if ($LASTEXITCODE -ne 0) { throw 'Could not install the pinned Rust 1.98.1 toolchain.' }
    } else { Write-Host 'Using installed Rust 1.98.1.' }
    Write-Host ("[build timing] Pinned Rust availability: {0:N2} s" -f $toolchainTimer.Elapsed.TotalSeconds)
    $env:RUSTUP_TOOLCHAIN = '1.98.1'
    $fixtureTimer = [Diagnostics.Stopwatch]::StartNew()
    & cargo test --locked --manifest-path (Join-Path $root 'launcher/src-tauri/src/capture_transport/portable-tests/Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'Launcher capture transport tests failed.' }
    & cargo test --locked --manifest-path (Join-Path $root 'launcher/src-tauri/src/fork_profile/portable-tests/Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'Personal fork profile tests failed.' }
    Write-Host ("[build timing] Launcher capture/profile fixtures: {0:N2} s" -f $fixtureTimer.Elapsed.TotalSeconds)
    $buildArguments = @{}
    if ($PreparedSourceDirectory) { $buildArguments.PreparedSourceDirectory = $PreparedSourceDirectory }
    & (Join-Path $PSScriptRoot 'build.ps1') @buildArguments
    $exe = Join-Path $root 'target/launcher/release/leila.exe'
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'The full launcher build did not produce leila.exe.' }
    Write-Host 'Automatic diagnostics are included in this launcher and its embedded engine.'
    Write-Host "Run: $exe"
    Write-Host 'Use Launch normally. After exit, choose Show diagnostics and attach the ZIP to chat.'
} finally {
    Write-Host ("[build timing] Automatic-capture build attempt: {0:N2} s" -f $buildTimer.Elapsed.TotalSeconds)
    foreach ($key in $saved.Keys) {
        [Environment]::SetEnvironmentVariable($key, $saved[$key], 'Process')
    }
}

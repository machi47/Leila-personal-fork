param(
    [switch]$SkipEngine,
    [string]$PreparedSourceDirectory
)
$ErrorActionPreference = 'Continue'
$PSDefaultParameterValues['*:ErrorAction'] = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$buildTimer = [Diagnostics.Stopwatch]::StartNew()

function Invoke-TimedBuildStep {
    param([string]$Name, [scriptblock]$Operation)
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $completed = $false
    Write-Host "[$([DateTime]::UtcNow.ToString('o'))] Starting $Name"
    try {
        & $Operation
        $completed = $true
    } finally {
        $outcome = if ($completed) { 'completed' } else { 'failed' }
        Write-Host ("[build timing] {0}: {1:N2} s ({2})" -f $Name, $timer.Elapsed.TotalSeconds, $outcome)
    }
}

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$engine = Join-Path $root 'engine'
$launcher = Join-Path $root 'launcher'
$out = Join-Path $launcher 'src-tauri\resources\engine'
$target = Join-Path $root 'target'
$provenance = Get-Content -LiteralPath (Join-Path $root 'performance-provenance.json') -Raw | ConvertFrom-Json
if ($PreparedSourceDirectory) {
    $src = [IO.Path]::GetFullPath($PreparedSourceDirectory)
} elseif ($env:LEILA_PREPARED_SOURCE) {
    $src = [IO.Path]::GetFullPath($env:LEILA_PREPARED_SOURCE)
} else {
    # Keep each exact tree stable between local builds without deleting an old
    # tree when patches change. Dirty selected trees are rejected by preparation.
    $src = Join-Path (Join-Path $target 'prepared-engine') ([string]$provenance.preparedEngineTree)
}
$runtimeCopy = Join-Path $target 'leila-runtime.exe'
$analysisCopy = Join-Path $target 'leila-analysis.exe'

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
$env:RUSTFLAGS = "--remap-path-prefix=$cargoHome=cargo --remap-path-prefix=$rustupHome=rustup --remap-path-prefix=$src=leila --remap-path-prefix=$launcher=launcher -C link-arg=/PDBALTPATH:%_PDB%"

if (-not $SkipEngine) {
    Invoke-TimedBuildStep 'Verify prepared engine source' {
        & (Join-Path $PSScriptRoot 'prepare-candidate.ps1') -OutputDirectory $src
    }
    Push-Location $src
    try {
        # The GUI and engine can each pass unit tests while their environment
        # contract is broken. Exercise the actual reconstructed startup scrub
        # with the launcher's managed --set controls before packaging a runtime.
        Invoke-TimedBuildStep 'Launcher/engine startup contract' {
            & python (Join-Path $root 'scripts/test-capture-transport.py') --engine-source $src
            if ($LASTEXITCODE -ne 0) { throw 'Launcher/engine capture startup contract failed' }
        }
        $env:CARGO_TARGET_DIR = Join-Path $target 'engine'
        Invoke-TimedBuildStep 'Normal release engine (fat LTO)' {
            cargo build --release --locked --timings -p leila
            if ($LASTEXITCODE -ne 0) { throw 'engine build failed' }
        }
        Copy-Item (Join-Path $target 'engine\release\leila.exe') $runtimeCopy -Force
        # Keep diagnostic replay in a separate helper. The normal game process
        # retains its existing feature set and does not enable debug layers.
        Invoke-TimedBuildStep 'Diagnostics release helper (fat LTO)' {
            cargo build --release --locked --timings -p leila --features diagnostics
            if ($LASTEXITCODE -ne 0) { throw 'evidence analysis helper build failed' }
        }
        Copy-Item (Join-Path $target 'engine\release\leila.exe') $analysisCopy -Force
        $replayHelp = @(& $analysisCopy replay --help 2>&1)
        if ($LASTEXITCODE -ne 0) { throw 'the evidence helper replay capability probe failed' }
        foreach ($flag in @('--export-evidence', '--report-json', '--require-complete', '--no-merge')) {
            if (($replayHelp -join "`n") -notmatch [regex]::Escape($flag)) { throw "evidence helper is missing $flag" }
        }
    }
    finally { Pop-Location }

    $packagingTimer = [Diagnostics.Stopwatch]::StartNew()
    New-Item -ItemType Directory -Force $out | Out-Null
    $built = Join-Path $target 'engine\release'
    Copy-Item $runtimeCopy (Join-Path $out 'leila.exe') -Force
    Copy-Item $analysisCopy (Join-Path $out 'leila-analysis.exe') -Force
    Copy-Item (Join-Path $src 'LICENSE') (Join-Path $out 'LICENSE.txt') -Force
    Copy-Item (Join-Path $src 'THIRD-PARTY-NOTICES.txt') (Join-Path $out 'THIRD-PARTY-NOTICES.txt') -Force
    Copy-Item (Join-Path $engine 'starter-pipelines.bin') (Join-Path $out 'starter-pipelines.bin') -Force

    $fsrBase = 'https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX'
    $fsr = [ordered]@{
        'amd_fidelityfx_loader_dx12.dll'          = 'E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB'
        'amd_fidelityfx_framegeneration_dx12.dll' = 'E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6'
        'amd_fidelityfx_upscaler_dx12.dll'        = 'AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE'
    }
    $fsrDir = Join-Path $out 'amd'
    New-Item -ItemType Directory -Force $fsrDir | Out-Null
    foreach ($name in $fsr.Keys) {
        $to = Join-Path $fsrDir $name
        if (-not (Test-Path $to) -or (Get-FileHash $to -Algorithm SHA256).Hash -ne $fsr[$name]) {
            Invoke-WebRequest -Uri "$fsrBase/signedbin/$name" -OutFile $to -UseBasicParsing
        }
        if ((Get-FileHash $to -Algorithm SHA256).Hash -ne $fsr[$name]) { Remove-Item $to; throw "$name does not match its expected hash" }
    }
    $license = Join-Path $fsrDir 'LICENSE.md'
    if (-not (Test-Path $license)) { Invoke-WebRequest -Uri "$fsrBase/docs/license.md" -OutFile $license -UseBasicParsing }

    $key = Get-ChildItem (Join-Path $built 'build') -Directory -Filter 'leila-gpu-*' |
        ForEach-Object { Join-Path $_.FullName 'output' } |
        Where-Object { Test-Path $_ } |
        Sort-Object { (Get-Item $_).LastWriteTime } -Descending |
        ForEach-Object { Select-String -Path $_ -Pattern 'TRANSLATOR[^=]*=([0-9a-f]+)' } |
        Select-Object -First 1
    if (-not $key) { throw 'the translator key was not found in the engine build output' }
    $translator = $key.Matches[0].Groups[1].Value
    $hash = (Get-FileHash (Join-Path $out 'leila.exe') -Algorithm SHA256).Hash.ToLower()
    $analysisHash = (Get-FileHash (Join-Path $out 'leila-analysis.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
    $version = (Select-String -Path (Join-Path $src 'Cargo.toml') -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    Set-Content -Path (Join-Path $out 'engine.txt') -Value "$version`n$hash`n$translator`n$analysisHash" -NoNewline

    $provenancePath = Join-Path $root 'performance-provenance.json'
    if (Test-Path -LiteralPath $provenancePath) {
        $provenance = Get-Content -LiteralPath $provenancePath -Raw | ConvertFrom-Json
        $sourceCommit = (& git -C $root rev-parse HEAD 2>$null | Out-String).Trim()
        if ($LASTEXITCODE -ne 0) { $sourceCommit = $null }
        $sourceStatus = (& git -C $root status --porcelain --untracked-files=no 2>$null | Out-String).Trim()
        $sourceDirty = if ($LASTEXITCODE -eq 0) { [bool]$sourceStatus } else { $null }
        $buildManifest = [ordered]@{
            schema = 1
            sourceCommit = $sourceCommit
            sourceDirty = $sourceDirty
            preparedEngineTree = $provenance.preparedEngineTree
            engineBuildName = $env:LEILA_BUILD_NAME
            upstreamCommit = $provenance.upstreamCommit
            sourcePatches = @($provenance.baselinePatches) + @($provenance.performancePatches)
            executableSha256 = $hash
            analysisExecutableSha256 = $analysisHash
            analysisFeatures = @('diagnostics', 'record')
            translatorKey = $translator
            rustToolchain = (& rustc --version | Out-String).Trim()
            profile = 'release'
            automaticDiagnosticsSchema = 1
            automaticEvidenceSchema = 1
            archiveMaxBytes = 469762048
            builtUtc = [DateTime]::UtcNow.ToString('o')
            gameValidated = $false
        }
        $buildManifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath (Join-Path $out 'performance-build.json') -Encoding UTF8
    }
    Write-Host ("[build timing] Engine resources and manifest: {0:N2} s" -f $packagingTimer.Elapsed.TotalSeconds)
}

foreach ($f in 'leila.exe', 'leila-analysis.exe', 'engine.txt') {
    if (-not (Test-Path (Join-Path $out $f))) { throw "The engine is not built: $f is missing from $out" }
}

$env:CARGO_TARGET_DIR = Join-Path $target 'launcher'
Push-Location $launcher
try {
    Invoke-TimedBuildStep 'Launcher npm dependencies' {
        npm ci
        if ($LASTEXITCODE -ne 0) { throw 'npm ci failed' }
    }
    Invoke-TimedBuildStep 'Launcher settings ordering tests' {
        node --test tests/settings-save-queue.test.mjs
        if ($LASTEXITCODE -ne 0) { throw 'Launcher settings save/launch ordering tests failed' }
    }
    Invoke-TimedBuildStep 'Launcher release (thin LTO, 16 codegen units)' {
        npm run release
        if ($LASTEXITCODE -ne 0) { throw 'launcher build failed' }
    }
}
finally { Pop-Location }

$exe = Join-Path $target 'launcher\release\leila.exe'
$sha = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
Write-Host "Built $exe"
Write-Host "SHA-256 $sha"
Write-Host ("[build timing] Full engine/launcher build: {0:N2} s" -f $buildTimer.Elapsed.TotalSeconds)

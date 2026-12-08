#Requires -Version 5.1
[CmdletBinding()]
param(
    [ValidateSet('Candidate', 'Baseline', 'Both')][string]$Variant = 'Candidate',
    [string]$OutputDirectory,
    [ValidateRange(0, 9999)][int]$BaselinePatchCount = 0,
    [switch]$SkipSdk
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($env:OS -ne 'Windows_NT') { throw 'Build the runtime on Windows with Rust, Git, and Visual Studio C++ Build Tools installed.' }
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$provenance = Get-Content -LiteralPath (Join-Path $root 'performance-provenance.json') -Raw | ConvertFrom-Json
$completeRecipe = @($provenance.baselinePatches) + @($provenance.performancePatches)
if ($BaselinePatchCount -ne 0 -and
    ($BaselinePatchCount -lt @($provenance.baselinePatches).Count -or $BaselinePatchCount -ge $completeRecipe.Count)) {
    throw 'BaselinePatchCount must retain the complete original baseline and be smaller than the candidate recipe.'
}
foreach ($command in @('git', 'cargo', 'rustup')) {
    if (-not (Get-Command $command -ErrorAction SilentlyContinue)) { throw "Missing $command. Install the prerequisites listed in performance-kit/README.md." }
}
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $root 'performance-build' }
$buildId = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssZ') + '-' + [Guid]::NewGuid().ToString('N').Substring(0,8)
$outputRoot = Join-Path ([IO.Path]::GetFullPath($OutputDirectory)) $buildId
[void][IO.Directory]::CreateDirectory($outputRoot)
$transcript = Join-Path $outputRoot 'build.log'
$savedEnvironment = @{}
foreach ($key in @('CARGO_TARGET_DIR', 'RUSTUP_TOOLCHAIN', 'RUSTFLAGS')) {
    $savedEnvironment[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}
$oldTls = [Net.ServicePointManager]::SecurityProtocol
$transcribing = $false

function Invoke-Checked {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed with exit code $LASTEXITCODE. See $transcript." }
}

function Get-VerifiedDownload {
    param([string]$Uri, [string]$Destination, [string]$Sha256)
    $temporary = $Destination + '.download'
    try {
        Invoke-WebRequest -Uri $Uri -OutFile $temporary -UseBasicParsing
        $actual = (Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash
        if ($actual -ne $Sha256) { throw "SHA-256 mismatch for $([IO.Path]::GetFileName($Destination))." }
        Move-Item -LiteralPath $temporary -Destination $Destination
    } finally {
        if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary -Force }
    }
}

try {
    Start-Transcript -LiteralPath $transcript | Out-Null
    $transcribing = $true
    [Net.ServicePointManager]::SecurityProtocol = $oldTls -bor [Net.SecurityProtocolType]::Tls12
    Write-Host "Upstream source: $($provenance.upstreamCommit)"
    Write-Host 'Building experimental source; game performance and image quality require a run on the target GPU.'
    Invoke-Checked 'rustup' @('toolchain', 'install', '1.98.1', '--profile', 'minimal')
    Invoke-Checked 'rustup' @('target', 'add', '--toolchain', '1.98.1', 'x86_64-pc-windows-msvc')
    $env:RUSTUP_TOOLCHAIN = '1.98.1'
    # Use the same release options for both variants. Inherited experimental
    # compiler flags must not silently change an A/B comparison.
    $env:RUSTFLAGS = '-C link-arg=/PDBALTPATH:%_PDB%'
    $variants = if ($Variant -eq 'Both') { @('Baseline', 'Candidate') } else { @($Variant) }
    foreach ($selected in $variants) {
        $destination = Join-Path $outputRoot $selected.ToLowerInvariant()
        [void][IO.Directory]::CreateDirectory($destination)
        $source = Join-Path $destination 'source'
        Copy-Item -LiteralPath (Join-Path $root 'engine/base-d') -Destination $source -Recurse
        $patches = @($provenance.baselinePatches)
        if ($selected -eq 'Candidate') {
            $patches = $completeRecipe
        } elseif ($BaselinePatchCount -gt 0) {
            $patches = @($completeRecipe | Select-Object -First $BaselinePatchCount)
        }
        $applied = @()
        Push-Location $source
        try {
            $gitOptions = @('-c','user.name=Leila Performance Build','-c','user.email=leila-performance@localhost','-c','core.autocrlf=false')
            Invoke-Checked 'git' ($gitOptions + @('init','--quiet'))
            Invoke-Checked 'git' ($gitOptions + @('add','--all','--force'))
            Invoke-Checked 'git' ($gitOptions + @('commit','--quiet','--message','Leila V2 vendored base'))
            foreach ($patch in $patches) {
                $path = Join-Path $root ([string]$patch.path)
                if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne [string]$patch.sha256) { throw "Patch integrity check failed: $($patch.path)" }
                Invoke-Checked 'git' ($gitOptions + @('am','--quiet',$path))
                $applied += [ordered]@{ path = $patch.path; sha256 = $patch.sha256 }
            }
            $preparedTree = (& git rev-parse 'HEAD^{tree}' | Out-String).Trim()
            if ($LASTEXITCODE -ne 0 -or $preparedTree -cnotmatch '^[0-9a-f]{40}$') { throw 'Prepared engine tree could not be identified.' }
            if ($selected -eq 'Candidate' -and $preparedTree -cne [string]$provenance.preparedEngineTree) {
                throw 'Candidate engine tree differs from the complete source recipe.'
            }
            if ($selected -eq 'Baseline' -and $BaselinePatchCount -eq 120 -and
                $preparedTree -cne 'dd7f5f6a3307f21f84356aa2a3a331c06c1040e4') {
                throw 'R6 baseline does not preserve the exact 106+14 exported engine.'
            }
            $env:CARGO_TARGET_DIR = Join-Path $destination 'target'
            Invoke-Checked 'cargo' @('+1.98.1','build','--release','--locked','--target','x86_64-pc-windows-msvc','-p','leila','--features','bench-remote')
        } finally { Pop-Location }
        $runtime = Join-Path $destination 'engine'
        [void][IO.Directory]::CreateDirectory($runtime)
        Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'x86_64-pc-windows-msvc/release/leila.exe') -Destination (Join-Path $runtime 'leila.exe')
        Copy-Item -LiteralPath (Join-Path $source 'LICENSE') -Destination (Join-Path $runtime 'LICENSE.txt')
        Copy-Item -LiteralPath (Join-Path $source 'THIRD-PARTY-NOTICES.txt') -Destination $runtime
        Copy-Item -LiteralPath (Join-Path $root 'engine/starter-pipelines.bin') -Destination $runtime
        if (-not $SkipSdk) {
            $sdk = Join-Path $runtime 'amd'
            [void][IO.Directory]::CreateDirectory($sdk)
            $sdkBase = 'https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX'
            $sdkFiles = [ordered]@{
                'amd_fidelityfx_loader_dx12.dll' = 'E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB'
                'amd_fidelityfx_framegeneration_dx12.dll' = 'E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6'
                'amd_fidelityfx_upscaler_dx12.dll' = 'AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE'
            }
            foreach ($name in $sdkFiles.Keys) {
                Get-VerifiedDownload "$sdkBase/signedbin/$name" (Join-Path $sdk $name) $sdkFiles[$name]
            }
            Invoke-WebRequest -Uri "$sdkBase/docs/license.md" -OutFile (Join-Path $sdk 'LICENSE.md') -UseBasicParsing
        }
        $manifest = [ordered]@{
            schema = 1; variant = $selected; upstreamCommit = $provenance.upstreamCommit
            sourcePatches = $applied; rustToolchain = '1.98.1'; target = 'x86_64-pc-windows-msvc'
            preparedEngineTree = $preparedTree; sourcePatchCount = $applied.Count
            profile = 'release'; features = @('record','bench-remote'); sdkCopied = (-not $SkipSdk)
            executableSha256 = (Get-FileHash -LiteralPath (Join-Path $runtime 'leila.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
            builtUtc = [DateTime]::UtcNow.ToString('o'); gameValidated = $false
        }
        $manifest | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath (Join-Path $runtime 'performance-build.json') -Encoding UTF8
        Write-Host "Built $selected CLI runtime: $(Join-Path $runtime 'leila.exe')"
        Write-Host "SHA-256: $($manifest.executableSha256)"
    }
    Write-Host "Select the resulting engine in performance-kit/Run-Leila-Performance.cmd. Build log: $transcript"
} finally {
    foreach ($key in $savedEnvironment.Keys) { [Environment]::SetEnvironmentVariable($key, $savedEnvironment[$key], 'Process') }
    [Net.ServicePointManager]::SecurityProtocol = $oldTls
    if ($transcribing) { Stop-Transcript | Out-Null }
}

#Requires -Version 5.1
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$OutputDirectory)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$timer = [Diagnostics.Stopwatch]::StartNew()
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$destination = [IO.Path]::GetFullPath($OutputDirectory)
$manifest = Get-Content -LiteralPath (Join-Path $root 'performance-provenance.json') -Raw | ConvertFrom-Json
$expectedTree = [string]$manifest.preparedEngineTree
if ($expectedTree -cnotmatch '^[0-9a-f]{40}$') { throw 'Provenance has no valid prepared engine tree.' }
$patches = @($manifest.baselinePatches) + @($manifest.performancePatches)
$expected = @($patches | ForEach-Object { [IO.Path]::GetFileName([string]$_.path) })
$actual = @(Get-ChildItem -LiteralPath (Join-Path $root 'engine/patches') -Filter '*.patch' | Sort-Object Name | ForEach-Object { $_.Name })
if (($expected -join "`n") -cne ($actual -join "`n")) { throw 'Patch inventory does not match provenance.' }
foreach ($patch in $patches) {
    if ((Get-FileHash -LiteralPath (Join-Path $root ([string]$patch.path)) -Algorithm SHA256).Hash -ine [string]$patch.sha256) {
        throw "Patch hash mismatch: $($patch.path)"
    }
}

# Verify the full source recipe as well as the resulting Git tree. A changed
# vendored base must not be hidden by reuse of an older, otherwise clean tree.
$base = Join-Path $root 'engine/base-d'
$recipeParts = [Collections.Generic.List[string]]::new()
$recipeParts.Add("tree=$expectedTree")
foreach ($file in Get-ChildItem -LiteralPath $base -File -Recurse -Force | Sort-Object FullName) {
    $relative = $file.FullName.Substring($base.Length + 1).Replace('\', '/')
    $encodedPath = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($relative))
    $recipeParts.Add("base:$encodedPath=$((Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash)")
}
foreach ($patch in $patches) { $recipeParts.Add("patch:$($patch.path)=$($patch.sha256)") }
$hasher = [Security.Cryptography.SHA256]::Create()
try { $recipeHash = ([BitConverter]::ToString($hasher.ComputeHash([Text.Encoding]::UTF8.GetBytes(($recipeParts -join "`n"))))).Replace('-', '').ToLowerInvariant() }
finally { $hasher.Dispose() }

$reuse = Test-Path -LiteralPath $destination
if ($reuse) {
    if (-not (Test-Path -LiteralPath (Join-Path $destination '.git') -PathType Container)) {
        throw "Prepared source exists without its own Git metadata: $destination. Nothing was removed; choose a different -OutputDirectory."
    }
} else {
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($destination))
    Copy-Item -LiteralPath $base -Destination $destination -Recurse
}
Push-Location $destination
try {
    $options = @('-c', 'user.name=Leila Candidate', '-c', 'user.email=leila@localhost', '-c', 'core.autocrlf=false', '-c', 'core.logAllRefUpdates=true')
    if (-not $reuse) {
        & git @options init --quiet
        if ($LASTEXITCODE -ne 0) { throw 'git init failed' }
        & git @options add --all --force
        if ($LASTEXITCODE -ne 0) { throw 'git add failed' }
        & git @options commit --quiet --message 'Verified source base'
        if ($LASTEXITCODE -ne 0) { throw 'base commit failed' }
        foreach ($patch in $patches) {
            & git @options am --quiet (Join-Path $root ([string]$patch.path))
            if ($LASTEXITCODE -ne 0) { throw "Patch did not apply: $($patch.path). The incomplete source was retained at $destination for inspection." }
        }
    }
    $tree = (& git rev-parse 'HEAD^{tree}' | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $tree -cne $expectedTree) {
        throw "Prepared source tree differs from provenance at $destination. Nothing was removed; choose a different prepared-source directory."
    }
    $status = @(& git @options status --porcelain --untracked-files=all)
    if ($LASTEXITCODE -ne 0 -or $status.Count -ne 0) {
        throw "Prepared source has local changes at $destination. Nothing was removed; preserve those changes and choose a different prepared-source directory."
    }
    $receiptPath = Join-Path $destination '.git/leila-source-recipe.json'
    if ($reuse) {
        if (-not (Test-Path -LiteralPath $receiptPath -PathType Leaf)) {
            throw "Prepared source has no verified recipe receipt at $destination. Nothing was removed; choose a fresh prepared-source directory once."
        }
        $receipt = Get-Content -LiteralPath $receiptPath -Raw | ConvertFrom-Json
        if ($receipt.schema -ne 1 -or $receipt.tree -cne $tree -or $receipt.recipeSha256 -cne $recipeHash) {
            throw "Prepared source recipe changed at $destination. Nothing was removed; choose a different prepared-source directory."
        }
    }

    # Cargo watches these paths in leila-gpu/build.rs. A missing packed-refs
    # causes rebuilds on every Cargo invocation. Only pack when absent, so a
    # successful reuse does not refresh the watched metadata's timestamps.
    if (-not (Test-Path -LiteralPath (Join-Path $destination '.git/packed-refs') -PathType Leaf)) {
        & git pack-refs --all
        if ($LASTEXITCODE -ne 0) { throw 'Could not prepare stable Git refs for Cargo.' }
    }
    foreach ($path in @('HEAD', 'logs/HEAD', 'packed-refs', 'refs/tags')) {
        $watched = (& git rev-parse --path-format=absolute --git-path $path | Out-String).Trim()
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $watched)) {
            throw "Cargo's watched Git metadata is missing: $path in $destination."
        }
    }
    if (-not $reuse) {
        [ordered]@{ schema = 1; tree = $tree; recipeSha256 = $recipeHash } |
            ConvertTo-Json | Set-Content -LiteralPath $receiptPath -Encoding utf8
    }
    $env:LEILA_BUILD_NAME = "engine-$($tree.Substring(0, 12))"
    $env:LEILA_PREPARED_SOURCE = $destination
    if ($env:GITHUB_ACTIONS -eq 'true' -and $env:GITHUB_ENV) {
        "LEILA_BUILD_NAME=$($env:LEILA_BUILD_NAME)" | Add-Content -LiteralPath $env:GITHUB_ENV -Encoding utf8
        "LEILA_PREPARED_SOURCE=$destination" | Add-Content -LiteralPath $env:GITHUB_ENV -Encoding utf8
    }
    $action = if ($reuse) { 'Reused' } else { 'Prepared' }
    Write-Host "$action verified source: $($patches.Count) patches; tree $tree; build $($env:LEILA_BUILD_NAME)"
} finally {
    Pop-Location
    Write-Host ("[build timing] Source preparation/verification: {0:N2} s" -f $timer.Elapsed.TotalSeconds)
}

#Requires -Version 5.1
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$OutputDirectory)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$destination = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $destination) { throw 'Candidate destination already exists; choose a fresh directory.' }
$manifest = Get-Content -LiteralPath (Join-Path $root 'performance-provenance.json') -Raw | ConvertFrom-Json
$patches = @($manifest.baselinePatches) + @($manifest.performancePatches)
$expected = @($patches | ForEach-Object { [IO.Path]::GetFileName([string]$_.path) })
$actual = @(Get-ChildItem -LiteralPath (Join-Path $root 'engine/patches') -Filter '*.patch' | Sort-Object Name | ForEach-Object { $_.Name })
if (($expected -join "`n") -cne ($actual -join "`n")) { throw 'Patch inventory does not match provenance.' }
foreach ($patch in $patches) {
    if ((Get-FileHash -LiteralPath (Join-Path $root ([string]$patch.path)) -Algorithm SHA256).Hash -ine [string]$patch.sha256) {
        throw "Patch hash mismatch: $($patch.path)"
    }
}
[void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($destination))
Copy-Item -LiteralPath (Join-Path $root 'engine/base-d') -Destination $destination -Recurse
Push-Location $destination
try {
    $options = @('-c', 'user.name=Leila Candidate', '-c', 'user.email=leila@localhost', '-c', 'core.autocrlf=false')
    & git @options init --quiet
    if ($LASTEXITCODE -ne 0) { throw 'git init failed' }
    & git @options add --all --force
    if ($LASTEXITCODE -ne 0) { throw 'git add failed' }
    & git @options commit --quiet --message 'Verified source base'
    if ($LASTEXITCODE -ne 0) { throw 'base commit failed' }
    foreach ($patch in $patches) {
        & git @options am --quiet (Join-Path $root ([string]$patch.path))
        if ($LASTEXITCODE -ne 0) { throw "Patch did not apply: $($patch.path)" }
    }
    $tree = (& git rev-parse 'HEAD^{tree}' | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $tree -cne [string]$manifest.preparedEngineTree) { throw 'Reconstructed source tree differs from provenance.' }
    Write-Host "Verified $($patches.Count) patches; source tree $tree"
} finally { Pop-Location }

#Requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true, Position=0)][string]$RunDirectory,
    [string]$CsvPath,
    [Nullable[long]]$StartUnixUs,
    [Nullable[long]]$EndUnixUs
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'Leila.Performance.psm1') -Force
$run = (Resolve-Path -LiteralPath $RunDirectory).Path
$manifestPath = Join-Path $run 'manifest.json'
if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) { throw "Missing manifest: $manifestPath" }
$manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
if (-not $CsvPath) {
    $CsvPath = Join-Path $run 'engine-frames.snapshot.csv'
    if (-not (Test-Path -LiteralPath $CsvPath -PathType Leaf)) { $CsvPath = Join-Path $run 'engine-frames.csv' }
}
if ($null -eq $StartUnixUs) { $StartUnixUs = $manifest.capture.startUnixUs }
if ($null -eq $EndUnixUs) { $EndUnixUs = $manifest.capture.endUnixUs }
if ($null -eq $StartUnixUs -or $null -eq $EndUnixUs) {
    throw 'No completed gameplay markers. Start and finish a capture in the helper, or pass explicit -StartUnixUs and -EndUnixUs. Startup/menu frames are not selected automatically.'
}
$inputBefore = Get-LeilaFileIdentity $CsvPath
$analysis = Get-LeilaAnalysis -CsvPath $CsvPath -StartUnixUs $StartUnixUs -EndUnixUs $EndUnixUs
$inputAfter = Get-LeilaFileIdentity $CsvPath
if ($inputBefore.sha256 -ne $inputAfter.sha256 -or $inputBefore.bytes -ne $inputAfter.bytes) {
    throw 'CSV changed during analysis. Analyze engine-frames.snapshot.csv after the helper has completed its snapshot; no report was replaced.'
}
$analysis['inputIdentity'] = $inputAfter
$analysis['runLabel'] = $manifest.runLabel
$analysis['mode'] = $manifest.mode
$analysis['engine'] = $manifest.engine
$analysis['requestedProfile'] = $manifest.requestedProfile
$analysis['scene'] = $manifest.scene
if ($null -ne $manifest.capture.PSObject.Properties['monotonicElapsedSeconds'] -and $null -ne $manifest.capture.monotonicElapsedSeconds) {
    $clockDifference = [Math]::Abs($analysis.capture.requestedSeconds - [double]$manifest.capture.monotonicElapsedSeconds)
    $analysis.capture['wallVsMonotonicDifferenceSeconds'] = $clockDifference
    if ($clockDifference -gt 0.05) {
        $analysis.warnings += 'Wall-clock capture duration differs from the monotonic stopwatch by more than 50 ms. A clock adjustment may have invalidated timestamp-based selection.'
        $analysis.assessment.integrityIssues++
        $analysis.assessment.near60HostCadence = $null
    }
}
$evidence = @()
$logFiles = @(Get-ChildItem -LiteralPath $run -File -Filter '*.log')
$runtimeLog = Join-Path $run 'home\logs'
if (Test-Path -LiteralPath $runtimeLog -PathType Container) { $logFiles += @(Get-ChildItem -LiteralPath $runtimeLog -File) }
foreach ($file in $logFiles) {
    $hits = @(Select-String -LiteralPath $file.FullName -Pattern 'PC FidelityFX upscaler created|PC FidelityFX recorded its first host upscale|FSR 3 frame generation switched|FSR.*provider|FidelityFX.*(provider|async|context created|generation changed|input admission|failed|refus)|title frame|frame.interval|frame-rate|frame rate|refused.*upscale|generation.*failed|selected texture source snapshots|immutable selective texture prelude uploads|CPU texture refresh retained unchanged|adjacent readback copy commands joined' -ErrorAction SilentlyContinue)
    foreach ($hit in ($hits | Select-Object -First 100)) { $evidence += [ordered]@{ file = $file.FullName; line = $hit.LineNumber; text = $hit.Line } }
}
$analysis['runtimeEvidence'] = $evidence
$analysis['evidenceNote'] = 'Log matches are observations, not proof that the requested path remained active throughout the marked capture. Inspect render/output dimensions, provider, FG eligibility/transitions, texture/readback counters, and screenshots. At most the first 100 matching lines per log are summarized; retain the full logs for later failures.'
Write-LeilaJson -Path (Join-Path $run 'analysis.json') -Value $analysis
Write-LeilaHtmlReport -Analysis $analysis -Path (Join-Path $run 'report.html') -Title ("Leila: {0} / {1}" -f $manifest.runLabel, $manifest.mode)
$fpsText = if ($null -eq $analysis.timing.averageHostFps) { 'unknown' } else { '{0:N2}' -f $analysis.timing.averageHostFps }
Write-Host ("Host present cadence: {0} FPS; p95 {1:N3} ms; p99 {2:N3} ms. Displayed FPS: unmeasured." -f $fpsText, $analysis.timing.p95Ms, $analysis.timing.p99Ms)
foreach ($warning in $analysis.warnings) { Write-Warning $warning }
Write-Host ("Report: {0}" -f (Join-Path $run 'report.html'))

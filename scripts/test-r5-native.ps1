#Requires -Version 7.0
[CmdletBinding()]
param(
    [string]$EngineDirectory,
    [string]$ManifestPath = (Join-Path $PSScriptRoot '../engineering/parallel-r5/delivery/09-integration/native-tests.json'),
    [string]$ResultPath
)

# Kept injectable so the gate's failure/count behavior can be tested without
# substituting a fake native execution receipt for the real Windows run.
function Invoke-R5NativeGate {
    param(
        [Parameter(Mandatory=$true)][string]$ManifestPath,
        [Parameter(Mandatory=$true)][string]$ResultPath,
        [Parameter(Mandatory=$true)][scriptblock]$InvokeTest
    )
    $manifest = Get-Content -LiteralPath $ManifestPath -Raw | ConvertFrom-Json
    if ($manifest.schema -ne 1 -or $manifest.campaign -ne 'leila-r5-parallel-2026-12-07' -or
        @($manifest.required).Count -eq 0) { throw 'Invalid or empty R5 native manifest' }
    $seen = [Collections.Generic.HashSet[string]]::new()
    foreach ($case in $manifest.required) {
        $key = "$($case.crate)/$($case.features)/$($case.selector)"
        if (-not $case.crate -or -not $case.selector -or ($case.expectedCount -isnot [long] -and $case.expectedCount -isnot [int]) -or
            $case.expectedCount -le 0 -or -not $seen.Add($key)) {
            throw "Invalid, duplicate or zero-count R5 native selector: $key"
        }
    }
    $rows = [Collections.Generic.List[object]]::new()
    $report = [ordered]@{
        schema = 1; campaign = $manifest.campaign; sourceCommit = $env:GITHUB_SHA
        status = 'running'; requiredSelectors = @($manifest.required).Count
        expectedTests = ($manifest.required | Measure-Object -Property expectedCount -Sum).Sum
        executedTests = 0; selectedTests = 0
        nativeHalfProductionEnabled = $false; producerHeapProductionEnabled = $false
        storageIocpDefaultEnabled = $false; targetGpuValidated = $false; gameValidated = $false
        results = $rows
    }
    try {
        foreach ($case in $manifest.required) {
            $row = [ordered]@{
                crate = $case.crate; features = $case.features; selector = $case.selector
                expectedCount = $case.expectedCount; selectedCount = 0; passed = 0; failed = 0; ignored = 0
                status = 'not-run'
            }
            $rows.Add($row)
            $listArguments = @('--list')
            if ($case.exact) { $listArguments += '--exact' }
            $listing = & $InvokeTest $case $listArguments
            if ($listing.ExitCode -ne 0) { $row.status = 'list-failed'; throw "Cannot list required selector: $($case.selector)" }
            $selected = @($listing.Output | Where-Object { [string]$_ -match ': test$' }).Count
            $row.selectedCount = $selected
            $report.selectedTests += $selected
            if ($selected -ne $case.expectedCount) {
                $row.status = 'selection-mismatch'
                throw "R5 selector selected $selected tests; expected $($case.expectedCount): $($case.selector)"
            }
            $arguments = @('--nocapture', '--test-threads=1')
            if ($case.exact) { $arguments += '--exact' }
            $run = & $InvokeTest $case $arguments
            $summaries = [regex]::Matches(($run.Output -join "`n"), '(?m)^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;[^\r\n]*\r?$')
            $summary = if ($summaries.Count -eq 1) { $summaries[0] } else { $null }
            if ($null -ne $summary) {
                $row.passed = [int]$summary.Groups[2].Value
                $row.failed = [int]$summary.Groups[3].Value
                $row.ignored = [int]$summary.Groups[4].Value
                $report.executedTests += $row.passed + $row.failed
            }
            if ($run.ExitCode -ne 0 -or $null -eq $summary -or $summary.Groups[1].Value -ne 'ok' -or $row.passed -ne $case.expectedCount -or
                $row.failed -ne 0 -or $row.ignored -ne 0 -or
                ($run.Output -join "`n") -match '(?im)\b(skip(ping|ped)?|unavailable)\b.*\b(adapter|device|validator|heap|setup|fixture)\b|\b(adapter|device|validator|heap|setup|fixture)\b.*\b(skip(ping|ped)?|unavailable)\b') {
                $row.status = 'failed-or-unavailable'
                throw "R5 native test failed, skipped required setup, or executed the wrong count: $($case.selector)"
            }
            $row.status = 'passed'
        }
        $report.status = 'passed'
    } catch {
        $report.status = 'failed'
        $report.error = [string]$_
        throw
    } finally {
        $directory = Split-Path -Parent ([IO.Path]::GetFullPath($ResultPath))
        [void][IO.Directory]::CreateDirectory($directory)
        $report | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $ResultPath -Encoding utf8
    }
}

if ($MyInvocation.InvocationName -ne '.') {
    $ErrorActionPreference = 'Stop'
    if (-not $IsWindows) { throw 'R5 native qualification requires Windows; do not report a portable run as native.' }
    if (-not $EngineDirectory -or -not $ResultPath) { throw 'EngineDirectory and ResultPath are required.' }
    . (Join-Path $PSScriptRoot 'native-test-helpers.ps1')
    Push-Location $EngineDirectory
    try {
        Invoke-R5NativeGate -ManifestPath $ManifestPath -ResultPath $ResultPath -InvokeTest {
            param($case, $arguments)
            Invoke-NativeCargoTest -CrateName $case.crate -Selector $case.selector -Features $case.features -HarnessArguments $arguments
        }
    } finally { Pop-Location }
}

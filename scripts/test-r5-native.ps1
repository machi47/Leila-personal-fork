#Requires -Version 7.0
[CmdletBinding()]
param(
    [string]$EngineDirectory,
    [string]$ManifestPath = (Join-Path $PSScriptRoot '../engineering/parallel-r5/delivery/09-integration/native-tests.json'),
    [string]$ResultPath,
    [string]$ExpectedCampaign = 'leila-r5-parallel-2026-12-07'
)

# Kept injectable so the gate's failure/count behavior can be tested without
# substituting a fake native execution receipt for the real Windows run.
function Invoke-R5NativeGate {
    param(
        [Parameter(Mandatory=$true)][string]$ManifestPath,
        [Parameter(Mandatory=$true)][string]$ResultPath,
        [Parameter(Mandatory=$true)][scriptblock]$InvokeTest,
        [string]$ExpectedCampaign = 'leila-r5-parallel-2026-12-07'
    )
    $manifest = Get-Content -LiteralPath $ManifestPath -Raw | ConvertFrom-Json
    if (-not $ExpectedCampaign -or $manifest.schema -ne 1 -or $manifest.campaign -cne $ExpectedCampaign -or
        @($manifest.required).Count -eq 0) { throw 'Invalid or empty R5 native manifest' }
    $seen = [Collections.Generic.HashSet[string]]::new()
    foreach ($case in $manifest.required) {
        $key = "$($case.crate)/$($case.features)/$($case.selector)"
        if (-not $case.crate -or -not $case.selector -or ($case.expectedCount -isnot [long] -and $case.expectedCount -isnot [int]) -or
            $case.expectedCount -le 0 -or -not $seen.Add($key)) {
            throw "Invalid, duplicate or zero-count R5 native selector: $key"
        }
    }
    if ($manifest.requiredSelectors -ne @($manifest.required).Count -or
        $manifest.requiredTests -ne ($manifest.required | Measure-Object -Property expectedCount -Sum).Sum) {
        throw 'Native manifest declared counts do not match its required selectors'
    }
    $requiredEnvironment = [ordered]@{}
    if ($manifest.PSObject.Properties.Name -contains 'requiredEnvironment') {
        foreach ($property in $manifest.requiredEnvironment.PSObject.Properties) {
            if ($property.Name -cnotmatch '^LEILA_[A-Z0-9_]+$' -or $property.Value -isnot [string] -or
                [Environment]::GetEnvironmentVariable($property.Name, 'Process') -cne $property.Value) {
                throw "Required native environment is missing or differs: $($property.Name)"
            }
            $requiredEnvironment[$property.Name] = $property.Value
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
        requiredEnvironment = $requiredEnvironment
    }
    if ($env:LEILA_NATIVE_RUNTIME_RECEIPT) {
        $runtimePath = [IO.Path]::GetFullPath($env:LEILA_NATIVE_RUNTIME_RECEIPT)
        if (-not (Test-Path -LiteralPath $runtimePath -PathType Leaf)) {
            throw 'The installed native runtime receipt is missing'
        }
        $report.nativeRuntime = [ordered]@{
            installationReceiptSha256 = (Get-FileHash -LiteralPath $runtimePath -Algorithm SHA256).Hash.ToLowerInvariant()
            nativeTestAgility = $env:LEILA_NATIVE_TEST_AGILITY
            warpRequested = $env:LEILA_D3D12_WARP
            warpDll = $env:LEILA_WARP_DLL
            warpDllSha256 = $env:LEILA_WARP_DLL_SHA256
            agilityCoreSha256 = $env:LEILA_AGILITY_CORE_SHA256
            agilityLayersSha256 = $env:LEILA_AGILITY_LAYERS_SHA256
        }
    }
    try {
        foreach ($case in $manifest.required) {
            $runIgnored = ($case.PSObject.Properties.Name -contains 'runIgnored') -and $case.runIgnored -eq $true
            $row = [ordered]@{
                crate = $case.crate; features = $case.features; selector = $case.selector
                expectedCount = $case.expectedCount; selectedCount = 0; passed = 0; failed = 0; ignored = 0
                status = 'not-run'
                runIgnored = $runIgnored
            }
            $rows.Add($row)
            $listArguments = @('--list')
            if ($runIgnored) { $listArguments += '--ignored' }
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
            if ($runIgnored) { $arguments += '--ignored' }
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
        Invoke-R5NativeGate -ManifestPath $ManifestPath -ResultPath $ResultPath -ExpectedCampaign $ExpectedCampaign -InvokeTest {
            param($case, $arguments)
            Invoke-NativeCargoTest -CrateName $case.crate -Selector $case.selector -Features $case.features -HarnessArguments $arguments
        }
    } finally { Pop-Location }
}

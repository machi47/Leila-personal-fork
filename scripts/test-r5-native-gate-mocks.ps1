#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$RepoRoot,
    [string]$TestOutputDirectory = (Join-Path ([IO.Path]::GetTempPath()) ('leila-r5-gate-mocks-' + [guid]::NewGuid().ToString('N')))
)

# This script tests the gate's refusal/count logic with injected output only.
# It never compiles Rust, runs a native test, or qualifies Windows or a GPU.
$ErrorActionPreference = 'Stop'
$gateScript = Join-Path $RepoRoot 'scripts/test-r5-native.ps1'
if (-not (Test-Path -LiteralPath $gateScript -PathType Leaf)) { throw "Missing gate script: $gateScript" }
. $gateScript
[void][IO.Directory]::CreateDirectory($TestOutputDirectory)
$checks = [Collections.Generic.List[object]]::new()

function Invoke-MockScenario {
    param(
        [Parameter(Mandatory=$true)][string]$Name,
        [string]$Mode = 'success',
        [scriptblock]$MutateManifest,
        [bool]$MustRefuse = $false,
        [bool]$MustWriteReceipt = $true,
        [int]$ExpectedCount = 1,
        [bool]$Exact = $true,
        [bool]$RunIgnored = $false,
        [string]$ExpectedCampaign = 'leila-r5-parallel-2026-12-07'
    )
    $case = [ordered]@{
        crate = 'mock-crate'; features = ''; selector = 'mock::required'
        exact = $Exact; expectedCount = $ExpectedCount
        runIgnored = $RunIgnored
    }
    $manifest = [ordered]@{
        schema = 1; campaign = 'leila-r5-parallel-2026-12-07'
        required = @($case); requiredSelectors = 1; requiredTests = $ExpectedCount
    }
    if ($MutateManifest) { & $MutateManifest $manifest }
    $manifestFile = Join-Path $TestOutputDirectory ($Name + '-manifest.json')
    $receiptFile = Join-Path $TestOutputDirectory ($Name + '-receipt.json')
    $manifest | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $manifestFile -Encoding utf8
    $calls = [Collections.Generic.List[object]]::new()
    $invoke = {
        param($selectedCase, $harnessArguments)
        $isList = @($harnessArguments) -contains '--list'
        $hasExact = @($harnessArguments) -contains '--exact'
        if ((@($harnessArguments) -contains '--ignored') -ne $RunIgnored) { throw 'Gate did not explicitly select the required ignored-test group' }
        $calls.Add([pscustomobject]@{ listing = $isList; arguments = @($harnessArguments) })
        if ($hasExact -ne [bool]$selectedCase.exact) { throw 'Gate did not preserve exact selection mode' }
        if ($isList) {
            if ($Mode -eq 'list-throws') { throw 'Injected listing exception' }
            $n = [int]$selectedCase.expectedCount
            if ($Mode -eq 'zero-selection') { $n = 0 }
            if ($Mode -eq 'over-selection') { $n++ }
            $listed = @()
            for ($i = 0; $i -lt $n; $i++) { $listed += ('mock::required_' + $i + ': test') }
            $listed += "$n tests, 0 benchmarks"
            return [pscustomobject]@{ ExitCode = $(if ($Mode -eq 'listing-failure') { 7 } else { 0 }); Output = $listed }
        }
        if (@($harnessArguments) -notcontains '--nocapture' -or @($harnessArguments) -notcontains '--test-threads=1') {
            throw 'Gate omitted stable native harness arguments'
        }
        if ($Mode -eq 'run-throws') { throw 'Injected execution exception' }
        $n = [int]$selectedCase.expectedCount
        $summary = "test result: ok. $n passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"
        $runLines = @("running $n tests", 'test mock::required ... ok', '', $summary)
        $exitCode = 0
        switch ($Mode) {
            'ignored' { $runLines = @('test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s') }
            'nonzero-exit' { $exitCode = 101 }
            'failed-result' { $runLines = @('test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s'); $exitCode = 101 }
            'missing-summary' { $runLines = @('running 1 test', 'test mock::required ... ok') }
            'wrong-run-count' { $runLines = @('test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s') }
            'validator-unavailable' { $runLines = @('DXIL validator unavailable; skipping validation') + $runLines }
            'adapter-skipped' { $runLines = @('skipped: native adapter setup failed') + $runLines }
            'device-unavailable' { $runLines = @('device unavailable') + $runLines }
            'heap-skipped' { $runLines = @('no host descriptor heap; skipped') + $runLines }
            'ambiguous-summary' { $runLines = @($summary, 'test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s') }
            'failed-state-zero-count' { $runLines = @("test result: FAILED. $n passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s") }
            'embedded-summary' { $runLines = @('diagnostic echoed nested run: ' + $summary) }
        }
        return [pscustomobject]@{ ExitCode = $exitCode; Output = $runLines }
    }.GetNewClosure()
    $caught = $null
    try { Invoke-R5NativeGate -ManifestPath $manifestFile -ResultPath $receiptFile -InvokeTest $invoke -ExpectedCampaign $ExpectedCampaign }
    catch { $caught = [string]$_ }
    $receipt = if (Test-Path -LiteralPath $receiptFile -PathType Leaf) { Get-Content -LiteralPath $receiptFile -Raw | ConvertFrom-Json } else { $null }
    $problems = [Collections.Generic.List[string]]::new()
    if ($MustRefuse -and -not $caught) { $problems.Add('Gate accepted output or manifest that must be refused') }
    if (-not $MustRefuse -and $caught) { $problems.Add("Gate refused a valid exact-count run: $caught") }
    if ($MustWriteReceipt -and -not $receipt) { $problems.Add('Gate did not write the execution receipt') }
    if ($receipt) {
        if ($caught -and $receipt.status -ne 'failed') { $problems.Add('Thrown execution did not persist failed status') }
        if (-not $caught -and $receipt.status -ne 'passed') { $problems.Add('Accepted execution did not persist passed status') }
        foreach ($flag in @('nativeHalfProductionEnabled', 'producerHeapProductionEnabled', 'storageIocpDefaultEnabled', 'targetGpuValidated', 'gameValidated')) {
            if ($receipt.$flag -ne $false) { $problems.Add("Mock execution enabled or claimed production/native evidence: $flag") }
        }
        if (-not $MustRefuse) {
            if ($receipt.selectedTests -ne $ExpectedCount -or $receipt.executedTests -ne $ExpectedCount -or $receipt.expectedTests -ne $ExpectedCount) {
                $problems.Add('Success receipt lost exact selected/executed/expected counts')
            }
            if (@($calls).Count -ne 2) { $problems.Add('A valid selector must be listed once and executed once') }
        }
    }
    if ($Mode -in @('zero-selection', 'over-selection', 'listing-failure', 'list-throws') -and @($calls).Count -ne 1) {
        $problems.Add('Gate executed after a rejected list phase')
    }
    $row = [pscustomobject]@{
        name = $Name; status = $(if ($problems.Count -eq 0) { 'passed' } else { 'failed' })
        expectedRefusal = $MustRefuse; observedRefusal = [bool]$caught
        receiptStatus = $(if ($receipt) { $receipt.status } else { 'not-written' })
        mockCalls = @($calls).Count; errors = @($problems); observedError = $caught
    }
    $checks.Add($row)
    Write-Host ("{0}: {1}" -f $row.status.ToUpperInvariant(), $Name)
    foreach ($problem in $problems) { Write-Host ("  " + $problem) }
}

Invoke-MockScenario -Name 'exact-count-success'
Invoke-MockScenario -Name 'group-count-success' -ExpectedCount 2 -Exact $false
Invoke-MockScenario -Name 'explicit-ignored-group' -ExpectedCount 4 -Exact $false -RunIgnored $true
Invoke-MockScenario -Name 'missing-required-environment' -MustRefuse $true -MustWriteReceipt $false -MutateManifest {
    param($manifest)
    $name = 'LEILA_R6_GATE_TEST_' + [guid]::NewGuid().ToString('N').ToUpperInvariant()
    $manifest.requiredEnvironment = @{ $name = '1' }
}
Invoke-MockScenario -Name 'explicit-next-campaign' -ExpectedCampaign 'leila-r6-session-repair-2026-12-07' -MutateManifest {
    param($manifest)
    $manifest.campaign = 'leila-r6-session-repair-2026-12-07'
}
Invoke-MockScenario -Name 'wrong-campaign' -MustRefuse $true -MustWriteReceipt $false -MutateManifest {
    param($manifest)
    $manifest.campaign = 'leila-r6-session-repair-2026-12-07'
}
Invoke-MockScenario -Name 'wrong-declared-selectors' -MustRefuse $true -MustWriteReceipt $false -MutateManifest {
    param($manifest)
    $manifest.requiredSelectors = 2
}
Invoke-MockScenario -Name 'wrong-declared-test-count' -MustRefuse $true -MustWriteReceipt $false -MutateManifest {
    param($manifest)
    $manifest.requiredTests = 2
}
foreach ($mode in @('zero-selection', 'over-selection', 'listing-failure', 'list-throws', 'ignored', 'nonzero-exit', 'failed-result', 'missing-summary', 'wrong-run-count', 'run-throws', 'validator-unavailable', 'adapter-skipped', 'device-unavailable', 'heap-skipped', 'ambiguous-summary', 'failed-state-zero-count', 'embedded-summary')) {
    Invoke-MockScenario -Name $mode -Mode $mode -MustRefuse $true
}
Invoke-MockScenario -Name 'duplicate-manifest' -MustRefuse $true -MustWriteReceipt $false -MutateManifest {
    param($manifest)
    $manifest.required += $manifest.required[0]
    $manifest.requiredSelectors = 2
    $manifest.requiredTests = 2
}
Invoke-MockScenario -Name 'zero-count-manifest' -MustRefuse $true -MustWriteReceipt $false -MutateManifest {
    param($manifest)
    $manifest.required[0].expectedCount = 0
    $manifest.requiredTests = 0
}
Invoke-MockScenario -Name 'empty-manifest' -MustRefuse $true -MustWriteReceipt $false -MutateManifest {
    param($manifest)
    $manifest.required = @()
    $manifest.requiredSelectors = 0
    $manifest.requiredTests = 0
}

$failed = @($checks | Where-Object status -eq 'failed').Count
$result = [ordered]@{
    schema = 1; kind = 'runner-behavior-mocks-only'; scriptUnderTest = $gateScript
    cases = $checks.Count; passed = $checks.Count - $failed; failed = $failed
    nativeTestsExecuted = 0; windowsQualified = $false; gpuQualified = $false
    results = $checks
}
$result | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $TestOutputDirectory 'mock-results.json') -Encoding utf8
Write-Host ("Mock-only checks: {0} passed; {1} failed; 0 native tests executed." -f ($checks.Count - $failed), $failed)
if ($failed -gt 0) { throw "$failed runner-behavior mock checks failed; see $TestOutputDirectory" }

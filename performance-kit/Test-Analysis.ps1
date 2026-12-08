#Requires -Version 5.1
# Deterministic fixtures validate analysis behavior. These are not game benchmarks.
[CmdletBinding()]
param()
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'Leila.Performance.psm1') -Force
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('leila-analysis-test-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($temporary)
$script:checks = 0
function Assert-True { param([bool]$Condition, [string]$Message) if (-not $Condition) { throw "FAILED: $Message" }; $script:checks++ }
function Assert-Close { param([double]$Actual, [double]$Expected, [double]$Tolerance, [string]$Message) Assert-True ([Math]::Abs($Actual - $Expected) -le $Tolerance) "$Message (actual $Actual; expected $Expected)" }
function Write-Fixture {
    param([string]$Path, [double[]]$Durations, [long]$Start = 1000000000000, [switch]$Loss, [switch]$Missing, [switch]$Partial, [switch]$Failed, [switch]$EmptyRecovery)
    $writer = New-Object IO.StreamWriter($Path, $false, (New-Object Text.UTF8Encoding($false)))
    try {
        $recoveryHeader = if ($EmptyRecovery) { ',close_failures,empty_recoveries' } else { '' }
        $zeroRecovery = if ($EmptyRecovery) { ',0,0' } else { '' }
        $writer.WriteLine('host_row,unix_us,frame_ms,present_status,rows_lost,draws,dropped,pipe_made,pipe_queued,shader_misses,events_lost,prep_ms,vram_used_mb' + $recoveryHeader)
        # A startup interval before the start marker is deliberately much slower.
        $writer.WriteLine("0,$($Start - 1),3000,0,0,0,0,0,0,0,0,,$zeroRecovery")
        $timestamp = $Start
        for ($i = 0; $i -lt $Durations.Count; $i++) {
            $timestamp += [long][Math]::Round(1000 * $Durations[$i])
            $rowNumber = $i + 1
            if ($Loss -and $i -ge 5) { $rowNumber++ }
            $lost = if ($Loss -and $i -eq 5) { '1' } else { '0' }
            $dropped = if ($Loss -and $i -eq 5) { '10' } else { '0' }
            $status = if ($Failed -and $i -eq 2) { '2' } else { '0' }
            $prep = if ($Missing) { '' } else { '1.5' }
            $frame = $Durations[$i].ToString('0.######', [Globalization.CultureInfo]::InvariantCulture)
            $recovery = if ($EmptyRecovery -and $i -eq 2) { ',1,1' } else { $zeroRecovery }
            $writer.WriteLine("$rowNumber,$timestamp,$frame,$status,$lost,7482,$dropped,0,0,0,0,$prep,16384$recovery")
        }
        if ($Partial) { $writer.Write('999999,123') }
    } finally { $writer.Dispose() }
    return $timestamp
}
try {
    # Parse every script without running Windows-only code.
    foreach ($file in @(Get-ChildItem -LiteralPath $PSScriptRoot -File | Where-Object { $_.Extension -in @('.ps1','.psm1') })) {
        $tokens = $null; $errors = $null
        [void][Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$errors)
        Assert-True ($errors.Count -eq 0) ("PowerShell syntax: $($file.Name): " + (($errors | ForEach-Object { $_.Message }) -join '; '))
    }
    $buildScript = Join-Path (Split-Path -Parent $PSScriptRoot) 'scripts/build-performance.ps1'
    if (Test-Path -LiteralPath $buildScript -PathType Leaf) {
        $tokens = $null; $errors = $null
        [void][Management.Automation.Language.Parser]::ParseFile($buildScript, [ref]$tokens, [ref]$errors)
        Assert-True ($errors.Count -eq 0) ('PowerShell syntax: build-performance.ps1: ' + (($errors | ForEach-Object { $_.Message }) -join '; '))
    }
    Assert-True ((ConvertTo-LeilaWindowsArgument 'C:\no-space\leila.exe') -eq 'C:\no-space\leila.exe') 'Unquoted simple Windows path'
    Assert-True ((ConvertTo-LeilaWindowsArgument '') -eq '""') 'Empty argument preserved'
    Assert-True ((ConvertTo-LeilaWindowsArgument 'C:\path with space\') -eq '"C:\path with space\\"') 'Trailing backslash quoted correctly'
    Assert-True ((ConvertTo-LeilaWindowsArgument 'a"b') -eq '"a\"b"') 'Embedded quote escaped correctly'

    # Validate the actual argument builder used by the launcher: diagnostics must
    # not retain a hidden 60 cap, and the capped target modes remain available.
    foreach ($case in @(
        @('DiagnosticUncapped','1000',1),
        @('DiagnosticUncappedFG','1000',2),
        @('Baseline60','60',1),
        @('Target120','60',2)
    )) {
        $profile = Get-LeilaLaunchProfile -Mode $case[0] -GameExecutable 'C:\Game Folder\game_scarlett_master.exe' -Switches ([ordered]@{LEILA_PC_FSR='1';LEILA_DLSS_MODE='quality';LEILA_BENCH_CSV='C:\Run Folder\frames.csv'})
        $arguments = $profile.Arguments
        $fpsIndex = [Array]::IndexOf($arguments, '--fps')
        Assert-True ($arguments[$fpsIndex + 1] -eq $case[1] -and $profile.EngineFpsValue -eq [int]$case[1]) ("$($case[0]): CLI FPS and recorded cap agree")
        $fgIndex = [Array]::IndexOf($arguments, '--framegen')
        if ($case[2] -eq 2) { Assert-True ($fgIndex -ge 0 -and $arguments[$fgIndex + 1] -eq '2' -and $profile.FrameGenerationFactor -eq 2) ("$($case[0]): requests exactly 2x FG") }
        else { Assert-True ($fgIndex -eq -1 -and $profile.FrameGenerationFactor -eq 1) ("$($case[0]): FG off") }
        Assert-True ($arguments[3] -eq '4k' -and $arguments -notcontains '--series-s' -and $arguments -contains 'LEILA_PC_FSR=1' -and $arguments -contains 'LEILA_DLSS_MODE=quality') ("$($case[0]): preserves Series X / 4K / PC FSR Quality")
        Assert-True ($arguments -contains 'LEILA_BENCH_CSV=C:\Run Folder\frames.csv' -and $arguments[1] -eq 'C:\Game Folder\game_scarlett_master.exe') ("$($case[0]): preserves game/evidence paths as complete arguments")
        Assert-True ($profile.RayTracing -eq 'software' -and $arguments -contains 'LEILA_BVH_BUILDER=1' -and $arguments -contains 'LEILA_HW_RT=0' -and $arguments -contains 'LEILA_RT_HARDWARE=0') ("$($case[0]): default preserves Software RT and prevents hardware auto-promotion")
        $textureKeys = @('LEILA_TEXTURE_DIRTY_MIPS','LEILA_TEXTURE_DIRTY_PARTS','LEILA_TEXTURE_SOURCE_SPANS','LEILA_TEXTURE_LOCAL_MAPPING','LEILA_TEXTURE_SELECTIVE_UPLOADS','LEILA_TEXTURE_ROW_BANDS')
        $optionalKeys = @($textureKeys) + @('LEILA_READBACK_JOIN','LEILA_FSR_ASYNC')
        foreach ($key in $optionalKeys) {
            Assert-True ($arguments -contains ($key + '=0')) ("$($case[0]): $key is explicitly off by default")
        }
        Assert-True (-not $profile.OptimizationFlags.textureDirtyMips -and -not $profile.OptimizationFlags.readbackJoin -and -not $profile.OptimizationFlags.fsrAsync) ("$($case[0]): all experimental requests are off by default")
        # Every combination proves that the two independent options neither
        # enable the texture bundle nor change a mode's FPS/FG request.
        foreach ($combination in 0..7) {
            $dirtyMips = ($combination -band 1) -ne 0
            $readbackJoin = ($combination -band 2) -ne 0
            $fsrAsync = ($combination -band 4) -ne 0
            $inputSwitches = [ordered]@{LEILA_PC_FSR='1'; LEILA_DLSS_MODE='quality'}
            foreach ($key in $optionalKeys) { $inputSwitches[$key] = 'stale' }
            $textureProfile = Get-LeilaLaunchProfile -Mode $case[0] -GameExecutable 'game.exe' -TextureDirtyMips:$dirtyMips -ReadbackJoin:$readbackJoin -FsrAsync:$fsrAsync -Switches $inputSwitches
            $textureArguments = $textureProfile.Arguments
            $context = "$($case[0])/texture=$dirtyMips/readback=$readbackJoin/async=$fsrAsync"
            foreach ($key in $textureKeys) {
                $expected = if ($dirtyMips) { '1' } else { '0' }
                Assert-True ($textureArguments -contains ($key + '=' + $expected) -and $textureProfile.OptimizationSwitches[$key] -eq $expected) ("$context`: $key agrees with the bundle request")
            }
            foreach ($setting in @(@('LEILA_READBACK_JOIN',$readbackJoin),@('LEILA_FSR_ASYNC',$fsrAsync))) {
                $expected = if ($setting[1]) { '1' } else { '0' }
                Assert-True ($textureArguments -contains ($setting[0] + '=' + $expected) -and $textureProfile.OptimizationSwitches[$setting[0]] -eq $expected) ("$context`: independent $($setting[0]) request is authoritative")
            }
            foreach ($key in $optionalKeys) {
                Assert-True (@($textureArguments | Where-Object { $_.StartsWith($key + '=') }).Count -eq 1 -and $inputSwitches[$key] -eq 'stale') ("$context`: exactly one $key without changing the caller dictionary")
            }
            foreach ($key in @('LEILA_RANGE_LOCK','LEILA_PRELUDE_UPLOADS')) {
                if ($dirtyMips) {
                    Assert-True ($textureArguments -contains ($key + '=1') -and $textureProfile.OptimizationSwitches[$key] -eq '1') ("$context`: required $key is enabled")
                } else {
                    Assert-True (-not $textureProfile.OptimizationSwitches.Contains($key) -and @($textureArguments | Where-Object { $_.StartsWith($key + '=') }).Count -eq 0) ("$context`: leaves existing $key defaults unchanged")
                }
            }
            Assert-True ($textureProfile.OptimizationFlags.textureDirtyMips -eq $dirtyMips -and $textureProfile.OptimizationFlags.readbackJoin -eq $readbackJoin -and $textureProfile.OptimizationFlags.fsrAsync -eq $fsrAsync) ("$context`: manifest booleans agree with requests")
            Assert-True ($textureProfile.RayTracing -eq 'software' -and $textureArguments -contains 'LEILA_BVH_BUILDER=1' -and $textureArguments[3] -eq '4k' -and $textureArguments -notcontains '--series-s' -and $textureArguments -contains 'LEILA_PC_FSR=1' -and $textureArguments -contains 'LEILA_DLSS_MODE=quality' -and $textureProfile.EngineFpsValue -eq [int]$case[1] -and $textureProfile.FrameGenerationFactor -eq $case[2]) ("$context`: preserves Software RT, Series X, 4K, FSR Quality and timing mode")
            if ($fsrAsync -and $case[2] -eq 1) {
                Assert-True ([Array]::IndexOf($textureArguments, '--framegen') -eq -1 -and $textureProfile.FsrAsyncApplicability -match 'frame generation off') ("$context`: async request never silently enables FG")
            } elseif ($fsrAsync) {
                Assert-True ($textureProfile.FsrAsyncApplicability -match 'runtime eligibility and provider acceptance') ("$context`: async request does not claim activation")
            } else {
                Assert-True ($textureProfile.FsrAsyncApplicability -eq 'not requested') ("$context`: async status stays off")
            }
        }
        $dependencySwitches = [ordered]@{LEILA_RANGE_LOCK='0'; LEILA_PRELUDE_UPLOADS='0'}
        $dependencyProfile = Get-LeilaLaunchProfile -Mode $case[0] -GameExecutable 'game.exe' -TextureDirtyMips -Switches $dependencySwitches
        foreach ($key in $dependencySwitches.Keys) {
            Assert-True (@($dependencyProfile.Arguments | Where-Object { $_.StartsWith($key + '=') }).Count -eq 1 -and $dependencyProfile.Arguments -contains ($key + '=1') -and $dependencySwitches[$key] -eq '0') ("$($case[0]): enabled texture bundle overrides disabled $key once without mutating caller")
        }
        foreach ($rt in @('Software','Off')) {
            $inputSwitches = [ordered]@{LEILA_PC_FSR='1'; LEILA_DLSS_MODE='quality'; LEILA_BVH_BUILDER='stale'; LEILA_HW_RT='1'; LEILA_BVH_MISS='0'; LEILA_MENU_RT='hardware'}
            $rtProfile = Get-LeilaLaunchProfile -Mode $case[0] -GameExecutable 'C:\Game Folder\game_scarlett_master.exe' -RayTracing $rt -Switches $inputSwitches
            $rtArguments = $rtProfile.Arguments
            $expectedBuilder = if ($rt -eq 'Software') { '1' } else { '0' }
            Assert-True ($rtProfile.RayTracing -eq $rt.ToLowerInvariant() -and $rtArguments -contains ('LEILA_BVH_BUILDER=' + $expectedBuilder) -and $rtArguments -contains ('LEILA_MENU_RT=' + $rt.ToLowerInvariant())) ("$($case[0])/$rt`: actual switches and manifest RT identity agree")
            Assert-True ($rtArguments -contains 'LEILA_HW_RT=0' -and $rtArguments -contains 'LEILA_RT_HARDWARE=0' -and $rtArguments -contains 'LEILA_BVH_MISS=1') ("$($case[0])/$rt`: explicit software/off routing and no automatic hardware RT")
            foreach ($entry in $rtProfile.RayTracingSwitches.GetEnumerator()) {
                Assert-True (@($rtArguments | Where-Object { $_.StartsWith($entry.Key + '=') }).Count -eq 1 -and $rtArguments -contains ($entry.Key + '=' + $entry.Value)) ("$($case[0])/$rt`: one authoritative value for $($entry.Key)")
            }
            Assert-True ($rtArguments[3] -eq '4k' -and $rtArguments -notcontains '--series-s' -and $rtArguments -contains 'LEILA_PC_FSR=1' -and $rtArguments -contains 'LEILA_DLSS_MODE=quality' -and $rtProfile.EngineFpsValue -eq [int]$case[1] -and $rtProfile.FrameGenerationFactor -eq $case[2]) ("$($case[0])/$rt`: RT selection preserves resolution/upscaler/FPS/FG settings")
            Assert-True ($inputSwitches.LEILA_BVH_BUILDER -eq 'stale' -and $inputSwitches.LEILA_HW_RT -eq '1' -and $inputSwitches.LEILA_MENU_RT -eq 'hardware') ("$($case[0])/$rt`: caller switches remain unchanged")
            if ($rt -eq 'Off') { Assert-True ($rtProfile.RayTracingQualityComparison -match 'changes lighting workload') ("$($case[0])/$rt`: RT-off image-quality difference is recorded") }
        }
    }
    $rejectedHardware = $false
    try { Get-LeilaLaunchProfile -Mode DiagnosticUncapped -GameExecutable 'game.exe' -RayTracing Hardware | Out-Null }
    catch [Management.Automation.ParameterBindingException] { $rejectedHardware = $true }
    Assert-True $rejectedHardware 'Unvalidated hardware RT is not exposed as a fidelity-equivalent capture mode'

    # Compile and exercise the exact asynchronous process-logging class without
    # the Windows Forms subclass, so this evidence is runnable on Linux too.
    $hostSource = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ProcessHost.cs'))
    $hostSource = $hostSource.Substring(0, $hostSource.IndexOf('    public sealed class CaptureForm')) + "`n}"
    $hostSource = $hostSource.Replace('using System.Windows.Forms;', '')
    if (-not ('LeilaPerformance.LoggedProcess' -as [type])) { Add-Type -TypeDefinition $hostSource }
    $childScript = Join-Path $temporary 'logger-child.ps1'
    [IO.File]::WriteAllText($childScript, @'
if ($env:LEILA_FIXTURE -ne 'explicit' -or $env:VICTORY_FIXTURE) { throw 'Child environment isolation failed' }
foreach ($name in @('LEILA_TEXTURE_DIRTY_MIPS','LEILA_TEXTURE_DIRTY_PARTS','LEILA_TEXTURE_SOURCE_SPANS','LEILA_TEXTURE_LOCAL_MAPPING','LEILA_TEXTURE_SELECTIVE_UPLOADS','LEILA_TEXTURE_ROW_BANDS','LEILA_RANGE_LOCK','LEILA_PRELUDE_UPLOADS','LEILA_READBACK_JOIN','LEILA_FSR_ASYNC')) {
    if ([Environment]::GetEnvironmentVariable($name, 'Process')) { throw ('Inherited optimization control leaked: ' + $name) }
}
1..1000 | ForEach-Object { [Console]::Out.WriteLine('out-' + $_); [Console]::Error.WriteLine('err-' + $_) }
'@)
    $childExe = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
    $logged = New-Object LeilaPerformance.LoggedProcess
    $outFile = Join-Path $temporary 'child.stdout.log'; $errFile = Join-Path $temporary 'child.stderr.log'
    $oldLeila = [Environment]::GetEnvironmentVariable('LEILA_FIXTURE', 'Process')
    $oldVictory = [Environment]::GetEnvironmentVariable('VICTORY_FIXTURE', 'Process')
    $oldOptimizations = [ordered]@{}
    foreach ($name in (@($optionalKeys) + @('LEILA_RANGE_LOCK','LEILA_PRELUDE_UPLOADS'))) { $oldOptimizations[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
    try {
        [Environment]::SetEnvironmentVariable('LEILA_FIXTURE', 'inherited', 'Process')
        [Environment]::SetEnvironmentVariable('VICTORY_FIXTURE', 'inherited', 'Process')
        foreach ($name in $oldOptimizations.Keys) { [Environment]::SetEnvironmentVariable($name, '1', 'Process') }
        $childArguments = (@('-NoProfile','-File',$childScript) | ForEach-Object { ConvertTo-LeilaWindowsArgument $_ }) -join ' '
        $logged.Start($childExe, $childArguments, $temporary, @{LEILA_FIXTURE='explicit'}, $outFile, $errFile)
        if (-not $logged.WaitForExit(15000)) { $logged.StopProbe(); [void]$logged.WaitForExit(3000); throw 'Fixture child timed out.' }
        Assert-True ($logged.ExitCode -eq 0) 'Async logger child completed with isolated environment'
        # Finish must release both writer handles while the Process still owns
        # its exit status. On Windows these readers reject an open write handle.
        Assert-True (([IO.File]::ReadAllLines($outFile)).Count -eq 1000) 'Async logger drains every stdout line'
        Assert-True (([IO.File]::ReadAllLines($errFile)).Count -eq 1000) 'Async logger drains every stderr line'
        Assert-True ($logged.LoggingErrors.Count -eq 0) 'Async logging reports no writer errors'
        $logged.Dispose() # The finally block deliberately repeats disposal.
    } finally {
        $logged.Dispose()
        [Environment]::SetEnvironmentVariable('LEILA_FIXTURE', $oldLeila, 'Process')
        [Environment]::SetEnvironmentVariable('VICTORY_FIXTURE', $oldVictory, 'Process')
        foreach ($name in $oldOptimizations.Keys) { [Environment]::SetEnvironmentVariable($name, $oldOptimizations[$name], 'Process') }
    }

    $smoothPath = Join-Path $temporary 'smooth.csv'
    $smoothEnd = Write-Fixture $smoothPath ([double[]](1..7200 | ForEach-Object { 16.666 }))
    $smooth = Get-LeilaAnalysis $smoothPath 1000000000000 $smoothEnd
    Assert-True ($smooth.samples.selected -eq 7200) 'Startup frame excluded; all marked complete intervals retained'
    Assert-Close $smooth.timing.averageHostFps (1000 / 16.666) 0.000001 'FPS is interval count divided by observed time'
    Assert-Close $smooth.timing.p99Ms 16.666 0.000001 'Nearest-rank p99'
    Assert-Close $smooth.capture.coverageFraction 1.0 0.000001 'Complete capture coverage'
    Assert-True ($null -eq $smooth.presentation.displayedFps) 'Displayed FPS is never invented from host FPS'
    Assert-True ($smooth.assessment.near60HostCadence -eq $true) 'Declared near-60 host screen passes smooth fixture'
    Assert-True ($smooth.assessment.verified60Rendered120Displayed -eq $false) 'A timing CSV never proves real60/display120'
    Assert-True ($smooth.counters.pipe_queued.aggregation -eq 'max') 'Pipeline queue depth is a gauge'

    $recoveryPath = Join-Path $temporary 'empty-recovery.csv'
    $recoveryEnd = Write-Fixture $recoveryPath ([double[]](1..4000 | ForEach-Object { 16.666667 })) -EmptyRecovery
    $recovery = Get-LeilaAnalysis $recoveryPath 1000000000000 $recoveryEnd
    Assert-True ($recovery.counters.close_failures.value -eq 1 -and $recovery.counters.empty_recoveries.value -eq 1) 'Release close failures and erased recordings retain their distinct counters'
    Assert-True ($recovery.samples.selected -eq 4000 -and $recovery.samples.malformedRows -eq 0) 'Empty recovery never removes measured intervals'
    Assert-True ($recovery.assessment.integrityIssues -gt 0 -and $null -eq $recovery.assessment.near60HostCadence) 'Erased GPU work invalidates an apparent near-60 result'
    Assert-True (($recovery.warnings -join ' ').Contains('equivalent-work speedup')) 'Erased command-list work is explained in the report'
    Assert-True ($null -eq $smooth.counters.empty_recoveries.value -and $smooth.counters.empty_recoveries.missingRows -eq 7200) 'Old capture recovery counters remain unknown, not zero'

    $mixedPath = Join-Path $temporary 'mixed.csv'
    $mixedEnd = Write-Fixture $mixedPath ([double[]]@(10,30))
    $mixed = Get-LeilaAnalysis $mixedPath 1000000000000 $mixedEnd
    Assert-Close $mixed.timing.averageHostFps 50 0.000001 'Does not average instantaneous FPS'
    Assert-Close $mixed.timing.p99Ms 30 0.000001 'Small-sample nearest rank'
    $boundary = Get-LeilaAnalysis $mixedPath 1000000005000 $mixedEnd
    Assert-True ($boundary.samples.selected -eq 1 -and $boundary.samples.boundaryIntervalsExcluded -eq 1) 'Interval crossing marker excluded, rather than clipping away its slow part'

    $badPath = Join-Path $temporary 'lost.csv'
    $badEnd = Write-Fixture $badPath ([double[]](1..1200 | ForEach-Object { 50 })) -Loss -Missing -Partial -Failed
    $bad = Get-LeilaAnalysis $badPath 1000000000000 $badEnd
    Assert-True ($bad.samples.missingHostSequenceRows -eq 1) 'Missing sequence row detected'
    Assert-True ($bad.counters.rows_lost.value -eq 1) 'Reported loss retained'
    Assert-True ($bad.counters.dropped.value -eq 10) 'Dropped rendering retained'
    Assert-True ($null -eq $bad.counters.prep_ms.value -and $bad.counters.prep_ms.missingRows -eq 1200) 'Blank telemetry stays unknown'
    Assert-True $bad.samples.partialTrailingRow 'Incomplete writer tail detected'
    Assert-True ($bad.presentation.failed -eq 1) 'Failed present is not silently discarded'
    Assert-True ($null -eq $bad.assessment.near60HostCadence) 'Invalid evidence does not pass/fail a performance target'
    Assert-True ($bad.timing.over33_333Ms -eq 1200) 'Slow frames stay in measured distribution'

    $html = Join-Path $temporary 'report.html'
    Write-LeilaHtmlReport $smooth $html '<script>alert(1)</script>'
    $htmlText = [IO.File]::ReadAllText($html)
    Assert-True ($htmlText -notmatch '<script>alert' -and $htmlText.Contains('&lt;script&gt;')) 'HTML report escapes labels'
    Assert-True ($htmlText.Contains('unknown (not recorded)')) 'Legacy evidence without optimization metadata stays unknown'
    $reportProfile = Get-LeilaLaunchProfile -Mode Baseline60 -GameExecutable 'game.exe' -TextureDirtyMips -FsrAsync
    $smooth['requestedProfile'] = [ordered]@{ optimizationFlags=$reportProfile.OptimizationFlags; optimizationSwitches=$reportProfile.OptimizationSwitches; fsrAsyncApplicability=$reportProfile.FsrAsyncApplicability }
    Write-LeilaHtmlReport $smooth $html
    $htmlText = [IO.File]::ReadAllText($html)
    Assert-True ($htmlText.Contains('Dirty texture bundle</th><td>on (requested)') -and $htmlText.Contains('Adjacent readback joins</th><td>off') -and $htmlText.Contains('Asynchronous FidelityFX generation</th><td>on (requested)')) 'HTML distinguishes all three independent requests'
    Assert-True ($htmlText.Contains('frame generation off') -and $htmlText.Contains('LEILA_TEXTURE_SELECTIVE_UPLOADS=1') -and $htmlText.Contains('LEILA_TEXTURE_ROW_BANDS=1') -and $htmlText.Contains('LEILA_PRELUDE_UPLOADS=1') -and $htmlText.Contains('LEILA_READBACK_JOIN=0')) 'HTML records exact bundle prerequisites and inactive async applicability'
    $smooth.requestedProfile.optimizationSwitches.LEILA_FSR_ASYNC = '<img src=x onerror=alert(1)>'
    Write-LeilaHtmlReport $smooth $html
    $htmlText = [IO.File]::ReadAllText($html)
    Assert-True (-not $htmlText.Contains('<img src=x') -and $htmlText.Contains('&lt;img src=x')) 'HTML safely encodes optimization metadata from a supplied manifest'
    $smooth.requestedProfile.optimizationSwitches.LEILA_FSR_ASYNC = '1'
    $json = Join-Path $temporary 'analysis.json'
    Write-LeilaJson $json $smooth
    Write-LeilaJson $json $bad
    $roundTrip = Get-Content -LiteralPath $json -Raw | ConvertFrom-Json
    Assert-True ($roundTrip.samples.selected -eq 1200 -and $null -eq $roundTrip.presentation.displayedFps) 'Atomic JSON replacement preserves nulls and data'

    # Exercise the standalone report script, including manifest resolution and log extraction.
    $integration = Join-Path $temporary 'integration'; [void][IO.Directory]::CreateDirectory($integration)
    Copy-Item -LiteralPath $smoothPath -Destination (Join-Path $integration 'engine-frames.snapshot.csv')
    Write-LeilaJson (Join-Path $integration 'manifest.json') ([ordered]@{ runLabel='fixture'; mode='Target120'; capture=@{startUnixUs=1000000000000;endUnixUs=$smoothEnd}; engine=@{sha256='fixture-only'}; requestedProfile=@{titleFpsCap=60}; scene=@{notes='synthetic test, not game evidence'} })
    & (Join-Path $PSScriptRoot 'Analyze-LeilaRun.ps1') -RunDirectory $integration
    Assert-True (Test-Path -LiteralPath (Join-Path $integration 'analysis.json')) 'Standalone analyzer writes JSON'
    Assert-True (Test-Path -LiteralPath (Join-Path $integration 'report.html')) 'Standalone analyzer writes HTML'
    Assert-True ([IO.File]::ReadAllText((Join-Path $integration 'report.html')).Contains('unknown (not recorded)')) 'Standalone analyzer supports older manifests without assuming controls were disabled'
    $integrationProfile = Get-LeilaLaunchProfile -Mode Target120 -GameExecutable 'game.exe' -TextureDirtyMips -ReadbackJoin -FsrAsync
    Write-LeilaJson (Join-Path $integration 'manifest.json') ([ordered]@{ runLabel='all-controls-fixture'; mode='Target120'; capture=@{startUnixUs=1000000000000;endUnixUs=$smoothEnd}; engine=@{sha256='fixture-only'}; requestedProfile=@{titleFpsCap=60;requestedFrameGenerationFactor=2;optimizationFlags=$integrationProfile.OptimizationFlags;optimizationSwitches=$integrationProfile.OptimizationSwitches;fsrAsyncApplicability=$integrationProfile.FsrAsyncApplicability}; scene=@{notes='synthetic test, not game evidence'} })
    [IO.File]::WriteAllLines((Join-Path $integration 'runtime.stdout.log'), @(
        'selected texture source snapshots (LEILA_TEXTURE_SOURCE_SPANS) copied_bytes=1024',
        'immutable selective texture prelude uploads bytes=1024',
        'CPU texture refresh retained unchanged mip/slice contents',
        'adjacent readback copy commands joined without changing bytes or waits',
        'async_workloads=true FidelityFX context created with bounded frame ownership',
        'async_requested=true FidelityFX actual context provider version=3.1.5',
        'async_workloads=true FidelityFX generation changed on=true',
        'FidelityFX configure failed; defer Present and retain inputs until a verified drain'
    ))
    & (Join-Path $PSScriptRoot 'Analyze-LeilaRun.ps1') -RunDirectory $integration
    $integratedAnalysis = Get-Content -LiteralPath (Join-Path $integration 'analysis.json') -Raw | ConvertFrom-Json
    Assert-True ($integratedAnalysis.requestedProfile.optimizationFlags.textureDirtyMips -and $integratedAnalysis.requestedProfile.optimizationFlags.readbackJoin -and $integratedAnalysis.requestedProfile.optimizationFlags.fsrAsync) 'Standalone analyzer preserves all three requested controls from JSON manifests'
    Assert-True ($integratedAnalysis.requestedProfile.optimizationSwitches.LEILA_TEXTURE_LOCAL_MAPPING -eq '1' -and $integratedAnalysis.requestedProfile.optimizationSwitches.LEILA_TEXTURE_ROW_BANDS -eq '1' -and $integratedAnalysis.requestedProfile.optimizationSwitches.LEILA_RANGE_LOCK -eq '1' -and $integratedAnalysis.requestedProfile.optimizationSwitches.LEILA_READBACK_JOIN -eq '1' -and $integratedAnalysis.requestedProfile.optimizationSwitches.LEILA_FSR_ASYNC -eq '1') 'Standalone analyzer retains exact optimization switch identity'
    Assert-True ($integratedAnalysis.runtimeEvidence.Count -eq 8) 'Standalone analyzer retains texture/readback activity, actual FG context/provider records and FG failures as runtime observations'
    Assert-True ($integratedAnalysis.engine.sha256 -eq 'fixture-only' -and $null -eq $integratedAnalysis.presentation.displayedFps) 'Additional controls preserve build identity and never invent displayed FPS'
    $snapshotHash = (Get-FileHash -LiteralPath (Join-Path $integration 'engine-frames.snapshot.csv') -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-True ($integratedAnalysis.inputIdentity.sha256 -eq $snapshotHash) 'Analysis identifies the actual stable CSV bytes for later comparisons'
    Assert-True ($integratedAnalysis.inputIdentity.bytes -eq (Get-Item -LiteralPath (Join-Path $integration 'engine-frames.snapshot.csv')).Length) 'Analysis retains the stable CSV byte length'
    Write-Host "PASS: $script:checks analysis/quoting/syntax checks. Synthetic fixtures only; no game performance was measured."
} finally {
    # Only this test's uniquely created temporary directory is removed.
    if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary -Recurse -Force }
}

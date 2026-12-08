# Dot-source from each native validation stage. Compiler-artifact metadata is
# authoritative: never pick a test executable by a filename glob or timestamp.
# The small receipt directory is outside the restored Cargo target cache and is
# shared only by sequential steps of this job.

function Initialize-NativeTestRuntime {
    param([Parameter(Mandatory=$true)][string]$Executable)
    if ($env:LEILA_NATIVE_TEST_AGILITY -ne '1') { return }
    if (-not [IO.Path]::IsPathFullyQualified($Executable) -or
        -not $env:LEILA_NATIVE_AGILITY_DIRECTORY -or
        -not [IO.Path]::IsPathFullyQualified($env:LEILA_NATIVE_AGILITY_DIRECTORY)) {
        throw 'Native test Agility setup requires absolute executable and installed runtime paths'
    }
    $files = @(
        @{ Name = 'D3D12Core.dll'; Hash = $env:LEILA_AGILITY_CORE_SHA256 },
        @{ Name = 'D3D12SDKLayers.dll'; Hash = $env:LEILA_AGILITY_LAYERS_SHA256 }
    )
    $destination = Join-Path ([IO.Path]::GetDirectoryName($Executable)) 'D3D12'
    [void][IO.Directory]::CreateDirectory($destination)
    foreach ($file in $files) {
        if ($file.Hash -cnotmatch '^[0-9a-f]{64}$') { throw "Missing pinned native runtime hash: $($file.Name)" }
        $source = Join-Path $env:LEILA_NATIVE_AGILITY_DIRECTORY $file.Name
        if (-not (Test-Path -LiteralPath $source -PathType Leaf) -or
            (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ine $file.Hash) {
            throw "Installed native runtime is missing or changed: $source"
        }
        $target = Join-Path $destination $file.Name
        if (-not (Test-Path -LiteralPath $target -PathType Leaf) -or
            (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ine $file.Hash) {
            Copy-Item -LiteralPath $source -Destination $target -Force
        }
        if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ine $file.Hash) {
            throw "Native test runtime deployment failed verification: $target"
        }
    }
}

function Get-NativeTestExecutable {
    param(
        [Parameter(Mandatory = $true)][string]$CrateName,
        [string]$Features = '',
        [ValidateSet('lib', 'bin')][string]$TargetKind = 'lib',
        [string]$BinName = ''
    )
    if ($TargetKind -eq 'bin' -and -not $BinName) {
        throw 'A binary test build requires its explicit Cargo target name'
    }
    if (-not $env:RUNNER_TEMP -or -not $env:CARGO_TARGET_DIR) {
        throw 'Native test stages must set RUNNER_TEMP and CARGO_TARGET_DIR'
    }
    $featureKey = (@($Features -split '[,\s]+' | Where-Object { $_ } | Sort-Object -Unique)) -join ','
    $request = [ordered]@{
        schema = 2
        sourceDirectory = (Get-Location).ProviderPath
        sourceCommit = $env:GITHUB_SHA
        runId = $env:GITHUB_RUN_ID
        runAttempt = $env:GITHUB_RUN_ATTEMPT
        crate = $CrateName
        features = $featureKey
        targetKind = $TargetKind
        binary = $BinName
        targetDirectory = $env:CARGO_TARGET_DIR
        buildTarget = $env:CARGO_BUILD_TARGET
        toolchain = $env:RUSTUP_TOOLCHAIN
        rustFlags = $env:RUSTFLAGS
        encodedRustFlags = $env:CARGO_ENCODED_RUSTFLAGS
        devDebug = $env:CARGO_PROFILE_DEV_DEBUG
        testDebug = $env:CARGO_PROFILE_TEST_DEBUG
        incremental = $env:CARGO_INCREMENTAL
        nativeTestAgility = $env:LEILA_NATIVE_TEST_AGILITY
        nativeAgilityDirectory = $env:LEILA_NATIVE_AGILITY_DIRECTORY
        agilityCoreSha256 = $env:LEILA_AGILITY_CORE_SHA256
        agilityLayersSha256 = $env:LEILA_AGILITY_LAYERS_SHA256
        warpDll = $env:LEILA_WARP_DLL
        warpDllSha256 = $env:LEILA_WARP_DLL_SHA256
    }
    $identity = $request | ConvertTo-Json -Depth 4 -Compress
    $key = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($identity))).ToLowerInvariant()
    $receiptDirectory = Join-Path $env:RUNNER_TEMP 'leila-native-test-builds'
    New-Item -ItemType Directory -Path $receiptDirectory -Force | Out-Null
    $receiptPath = Join-Path $receiptDirectory "$key.json"
    if (Test-Path -LiteralPath $receiptPath -PathType Leaf) {
        $receipt = Get-Content -LiteralPath $receiptPath -Raw | ConvertFrom-Json -ErrorAction Stop
        if ($receipt.schema -eq 2 -and $receipt.identity -eq $identity -and
            $null -ne $receipt.dynamicLibraryPaths -and @($receipt.dynamicLibraryPaths).Count -gt 0 -and
            [IO.Path]::IsPathRooted([string]$receipt.executable) -and
            (Test-Path -LiteralPath $receipt.executable -PathType Leaf) -and
            [IO.Path]::IsPathRooted([string]$receipt.manifestPath) -and
            (Test-Path -LiteralPath $receipt.manifestPath -PathType Leaf)) {
            Write-Host "Using built test executable: $($receipt.executable)"
            Initialize-NativeTestRuntime -Executable ([string]$receipt.executable)
            return $receipt
        }
        Write-Host "Test executable receipt is no longer usable; rebuilding $CrateName ($TargetKind; features='$featureKey')"
    }

    $arguments = @('test', '--locked', '-p', $CrateName)
    if ($TargetKind -eq 'bin') { $arguments += @('--bin', $BinName) } else { $arguments += '--lib' }
    if ($featureKey) { $arguments += @('--features', $featureKey) }
    $arguments += @('--no-run', '--message-format=json-render-diagnostics')
    Write-Host "[$([DateTime]::UtcNow.ToString('o'))] Building native test executable: cargo $($arguments -join ' ')"
    $artifacts = [Collections.Generic.List[object]]::new()
    $linkedPaths = [Collections.Generic.List[string]]::new()
    & cargo @arguments 2>&1 | ForEach-Object {
        $line = [string]$_
        $message = $null
        if ($line.StartsWith('{')) {
            try { $message = $line | ConvertFrom-Json -ErrorAction Stop } catch { $message = $null }
        }
        if ($null -eq $message) {
            Write-Host $line
        } elseif ($message.reason -eq 'compiler-artifact') {
            if ($message.profile.test -eq $true -and $message.executable -and
                $message.target.kind -contains $TargetKind -and
                ($TargetKind -ne 'bin' -or $message.target.name -eq $BinName)) {
                $artifacts.Add($message)
                Write-Host "Cargo test artifact: $($message.target.name) -> $($message.executable)"
            }
        } elseif ($message.reason -eq 'build-script-executed') {
            foreach ($path in @($message.linked_paths)) {
                if ($path) { $linkedPaths.Add([string]$path) }
            }
        } elseif ($message.reason -eq 'compiler-message' -and $message.message.rendered) {
            Write-Host $message.message.rendered
        } elseif ($message.reason -eq 'build-finished') {
            Write-Host "Cargo build finished; success=$($message.success)"
        }
    }
    $buildCode = $LASTEXITCODE
    if ($buildCode -ne 0) {
        throw "Native test build failed (exit $buildCode): $CrateName ($TargetKind; features='$featureKey')"
    }
    $candidates = @($artifacts | Group-Object -Property executable | ForEach-Object { $_.Group[0] })
    if ($candidates.Count -ne 1) {
        throw "Expected one Cargo test executable for $CrateName ($TargetKind); compiler-artifact metadata supplied $($candidates.Count)"
    }
    $artifact = $candidates[0]
    $executable = [string]$artifact.executable
    if (-not [IO.Path]::IsPathRooted($executable) -or -not (Test-Path -LiteralPath $executable -PathType Leaf)) {
        throw "Cargo reported a missing or non-absolute test executable: $executable"
    }
    $manifestPath = [string]$artifact.manifest_path
    if (-not [IO.Path]::IsPathRooted($manifestPath) -or -not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
        throw "Cargo did not identify the test package's manifest path: $CrateName"
    }
    # Cargo extends the loader's search path when running tests. Build-script
    # search paths outside the target output tree are deliberately excluded.
    $comparison = if ($IsWindows) { [StringComparison]::OrdinalIgnoreCase } else { [StringComparison]::Ordinal }
    $targetRoot = [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR, [string]$request.sourceDirectory)
    $targetPrefix = [IO.Path]::TrimEndingDirectorySeparator($targetRoot) + [IO.Path]::DirectorySeparatorChar
    $libraryPaths = [Collections.Generic.List[string]]::new()
    foreach ($linkedPath in $linkedPaths) {
        $path = $linkedPath -replace '^(dependency|crate|native|framework|all)=', ''
        $path = [IO.Path]::GetFullPath($path, [string]$request.sourceDirectory)
        if ($path.Equals($targetRoot, $comparison) -or $path.StartsWith($targetPrefix, $comparison)) {
            $libraryPaths.Add($path)
        }
    }
    $executableDirectory = [IO.Path]::GetDirectoryName($executable)
    $libraryPaths.Add($executableDirectory)
    if ([IO.Path]::GetFileName($executableDirectory) -eq 'deps') {
        $libraryPaths.Add([IO.Path]::GetDirectoryName($executableDirectory))
    }
    $rustcArguments = @('--print', 'target-libdir')
    if ($env:CARGO_BUILD_TARGET) { $rustcArguments += @('--target', $env:CARGO_BUILD_TARGET) }
    $sysrootPaths = @(& rustc @rustcArguments 2>&1)
    $sysrootCode = $LASTEXITCODE
    if ($sysrootCode -ne 0 -or $sysrootPaths.Count -ne 1 -or
        -not [IO.Path]::IsPathRooted([string]$sysrootPaths[0]) -or
        -not (Test-Path -LiteralPath ([string]$sysrootPaths[0]) -PathType Container)) {
        throw "Cannot preserve Cargo's sysroot library path: $($sysrootPaths -join ' ')"
    }
    $libraryPaths.Add([string]$sysrootPaths[0])
    $receipt = [ordered]@{
        schema = 2
        identity = $identity
        executable = $executable
        manifestPath = $manifestPath
        packageId = $artifact.package_id
        targetName = $artifact.target.name
        targetKind = @($artifact.target.kind)
        features = @($artifact.features)
        dynamicLibraryPaths = @($libraryPaths | Select-Object -Unique)
    }
    $temporaryPath = "$receiptPath.tmp"
    Initialize-NativeTestRuntime -Executable $executable
    $receipt | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $temporaryPath -Encoding utf8
    Move-Item -LiteralPath $temporaryPath -Destination $receiptPath -Force
    return [pscustomobject]$receipt
}

function Invoke-NativeCargoTest {
    param(
        [Parameter(Mandatory = $true)][string]$CrateName,
        [Parameter(Mandatory = $true)][string]$Selector,
        [string]$Features = '',
        [ValidateSet('lib', 'bin')][string]$TargetKind = 'lib',
        [string]$BinName = '',
        [string[]]$HarnessArguments = @()
    )
    Write-Host "[$([DateTime]::UtcNow.ToString('o'))] Native test selector: $CrateName / $Selector; target=$TargetKind; features='$Features'; harness=$($HarnessArguments -join ' ')"
    $artifact = Get-NativeTestExecutable -CrateName $CrateName -Features $Features -TargetKind $TargetKind -BinName $BinName
    $arguments = @($Selector) + $HarnessArguments
    $libraryVariable = if ($IsWindows) { 'PATH' } else { 'LD_LIBRARY_PATH' }
    $previousLibraryPath = [Environment]::GetEnvironmentVariable($libraryVariable, 'Process')
    $extension = $artifact.dynamicLibraryPaths -join [IO.Path]::PathSeparator
    # Cargo places build/output/sysroot paths before the inherited search path.
    $testLibraryPath = if ($null -eq $previousLibraryPath) { $extension } else { $extension + [IO.Path]::PathSeparator + $previousLibraryPath }
    # Cargo runs a package's test harness from its manifest directory. Preserve
    # that behavior, including tests that resolve relative fixture/cache paths.
    Push-Location ([IO.Path]::GetDirectoryName([string]$artifact.manifestPath))
    try {
        [Environment]::SetEnvironmentVariable($libraryVariable, $testLibraryPath, 'Process')
        $output = @(& $artifact.executable @arguments 2>&1 | ForEach-Object { Write-Host $_; $_ })
        $code = $LASTEXITCODE
    } finally {
        try { [Environment]::SetEnvironmentVariable($libraryVariable, $previousLibraryPath, 'Process') }
        finally { Pop-Location }
    }
    Write-Host "[$([DateTime]::UtcNow.ToString('o'))] Native test finished: $CrateName / $Selector; exit=$code"
    return [pscustomobject]@{ ExitCode = $code; Output = $output }
}

function Assert-CargoTests {
    param([string]$CrateName, [string]$Selector, [int]$ExpectedCount, [bool]$Exact = $false, [string]$Features = '')
    $arguments = @('--nocapture', '--test-threads=1')
    if ($Exact) { $arguments += '--exact' }
    Write-Host "Required native test count: $ExpectedCount; selector=$Selector"
    $run = Invoke-NativeCargoTest -CrateName $CrateName -Selector $Selector -Features $Features -HarnessArguments $arguments
    $summary = 'test result: ok\. {0} passed; 0 failed;' -f $ExpectedCount
    if ($run.ExitCode -ne 0 -or ($run.Output -join "`n") -notmatch $summary) {
        throw "Required native tests failed or did not run ($ExpectedCount expected): $Selector"
    }
}

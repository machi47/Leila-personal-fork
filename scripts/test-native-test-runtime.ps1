#Requires -Version 7.0
[CmdletBinding()]
param([string]$HelperPath = (Join-Path $PSScriptRoot 'native-test-helpers.ps1'))

# Portable deployment tests against the production helper and real temporary
# files. The fixture DLLs and EXE are inert bytes; nothing is loaded or executed.
$ErrorActionPreference = 'Stop'
. $HelperPath
if (-not (Get-Command Initialize-NativeTestRuntime -CommandType Function -ErrorAction SilentlyContinue)) {
    throw "Missing Initialize-NativeTestRuntime in helper: $HelperPath"
}

$controls = @('LEILA_NATIVE_TEST_AGILITY', 'LEILA_NATIVE_AGILITY_DIRECTORY', 'LEILA_AGILITY_CORE_SHA256', 'LEILA_AGILITY_LAYERS_SHA256')
$original = @{}
foreach ($name in $controls) { $original[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('leila-native-deployment-test-' + [guid]::NewGuid().ToString('N'))
$checks = 0
$windowsPathChecks = 0

function Assert-DeploymentCheck {
    param([bool]$Condition, [string]$Name)
    if (-not $Condition) { throw "Native runtime deployment test failed: $Name" }
    $script:checks++
    Write-Host "PASS: $Name"
}

function Assert-DeploymentRefusal {
    param([string]$Name, [string]$Message, [scriptblock]$Action)
    $caught = $null
    try { & $Action } catch { $caught = $_.Exception.Message }
    Assert-DeploymentCheck ($null -ne $caught -and $caught.Contains($Message)) "$Name (received: $caught)"
}

function Get-FixtureHash {
    param([byte[]]$Bytes)
    $hash = [Security.Cryptography.SHA256]::Create()
    try { return ([BitConverter]::ToString($hash.ComputeHash($Bytes))).Replace('-', '').ToLowerInvariant() }
    finally { $hash.Dispose() }
}

function Assert-FixtureBytes {
    param([string]$Path, [byte[]]$Expected, [string]$Name)
    $actual = [IO.File]::ReadAllBytes($Path)
    Assert-DeploymentCheck ([Convert]::ToBase64String($actual) -ceq [Convert]::ToBase64String($Expected)) $Name
}

try {
    [void][IO.Directory]::CreateDirectory($temporary)
    $sourceDirectory = Join-Path $temporary 'installed runtime [source]'
    $executableDirectory = Join-Path $temporary 'test executable [debug]'
    [void][IO.Directory]::CreateDirectory($sourceDirectory)
    [void][IO.Directory]::CreateDirectory($executableDirectory)
    $executable = Join-Path $executableDirectory 'fixture-tests.exe'
    [byte[]]$executableBytes = [Text.Encoding]::UTF8.GetBytes('Inert deployment test fixture; not an executable.')
    [IO.File]::WriteAllBytes($executable, $executableBytes)
    $fixtures = @(
        @{ Name = 'D3D12Core.dll'; Control = 'LEILA_AGILITY_CORE_SHA256'; Bytes = [byte[]](0..255) },
        @{ Name = 'D3D12SDKLayers.dll'; Control = 'LEILA_AGILITY_LAYERS_SHA256'; Bytes = [byte[]](255..0) }
    )
    foreach ($fixture in $fixtures) {
        $fixture.Path = Join-Path $sourceDirectory $fixture.Name
        $fixture.Hash = Get-FixtureHash $fixture.Bytes
        [IO.File]::WriteAllBytes($fixture.Path, $fixture.Bytes)
    }

    # Invalid inputs must remain irrelevant when this deployment is not opted in.
    [Environment]::SetEnvironmentVariable('LEILA_NATIVE_AGILITY_DIRECTORY', 'relative-missing-runtime', 'Process')
    foreach ($fixture in $fixtures) { [Environment]::SetEnvironmentVariable($fixture.Control, $null, 'Process') }
    $noOpDirectory = Join-Path $temporary 'opt-out-must-not-create'
    foreach ($setting in @($null, '0', 'true', '01')) {
        [Environment]::SetEnvironmentVariable('LEILA_NATIVE_TEST_AGILITY', $setting, 'Process')
        Initialize-NativeTestRuntime -Executable (Join-Path $noOpDirectory 'missing-tests.exe')
        Assert-DeploymentCheck (-not (Test-Path -LiteralPath $noOpDirectory)) "opt-out '$setting' does not validate, copy, or create a directory"
    }

    $env:LEILA_NATIVE_TEST_AGILITY = '1'
    $env:LEILA_NATIVE_AGILITY_DIRECTORY = $sourceDirectory
    foreach ($fixture in $fixtures) { [Environment]::SetEnvironmentVariable($fixture.Control, $fixture.Hash, 'Process') }
    Initialize-NativeTestRuntime -Executable $executable
    $destination = Join-Path $executableDirectory 'D3D12'
    foreach ($fixture in $fixtures) {
        $fixture.Target = Join-Path $destination $fixture.Name
        Assert-FixtureBytes $fixture.Target $fixture.Bytes "$($fixture.Name) is copied byte-for-byte beside the EXE in D3D12"
    }
    Assert-DeploymentCheck (@(Get-ChildItem -LiteralPath $destination -File).Count -eq 2) 'deployment contains exactly the two requested runtime files'
    Assert-FixtureBytes $executable $executableBytes 'deployment preserves the test executable'

    # A receipt hit should not rewrite already verified runtime files.
    $oldWriteTime = [DateTime]::new(2001, 2, 3, 4, 5, 6, [DateTimeKind]::Utc)
    foreach ($fixture in $fixtures) { [IO.File]::SetLastWriteTimeUtc($fixture.Target, $oldWriteTime) }
    Initialize-NativeTestRuntime -Executable $executable
    foreach ($fixture in $fixtures) {
        Assert-DeploymentCheck ([IO.File]::GetLastWriteTimeUtc($fixture.Target) -eq $oldWriteTime) "$($fixture.Name) is not rewritten when its deployed hash is valid"
        [IO.File]::AppendAllText($fixture.Target, 'corrupted deployed fixture')
    }
    Initialize-NativeTestRuntime -Executable $executable
    foreach ($fixture in $fixtures) {
        Assert-FixtureBytes $fixture.Target $fixture.Bytes "$($fixture.Name) corruption is repaired from the verified source"
    }

    # Valid existing targets must not conceal invalid pins or damaged sources.
    foreach ($fixture in $fixtures) {
        [Environment]::SetEnvironmentVariable($fixture.Control, $null, 'Process')
        Assert-DeploymentRefusal "missing $($fixture.Name) hash is rejected" "Missing pinned native runtime hash: $($fixture.Name)" {
            Initialize-NativeTestRuntime -Executable $executable
        }
        [Environment]::SetEnvironmentVariable($fixture.Control, ('g' * 64), 'Process')
        Assert-DeploymentRefusal "malformed $($fixture.Name) hash is rejected" "Missing pinned native runtime hash: $($fixture.Name)" {
            Initialize-NativeTestRuntime -Executable $executable
        }
        [Environment]::SetEnvironmentVariable($fixture.Control, $fixture.Hash, 'Process')

        Remove-Item -LiteralPath $fixture.Path
        Assert-DeploymentRefusal "missing $($fixture.Name) source is rejected despite a valid target" 'Installed native runtime is missing or changed:' {
            Initialize-NativeTestRuntime -Executable $executable
        }
        [IO.File]::WriteAllBytes($fixture.Path, $fixture.Bytes)
        [IO.File]::AppendAllText($fixture.Path, 'corrupted installed fixture')
        Assert-DeploymentRefusal "changed $($fixture.Name) source is rejected despite a valid target" 'Installed native runtime is missing or changed:' {
            Initialize-NativeTestRuntime -Executable $executable
        }
        Assert-FixtureBytes $fixture.Target $fixture.Bytes "rejected $($fixture.Name) source leaves the verified target intact"
        [IO.File]::WriteAllBytes($fixture.Path, $fixture.Bytes)
    }

    Assert-DeploymentRefusal 'relative executable path is rejected' 'requires absolute executable and installed runtime paths' {
        Initialize-NativeTestRuntime -Executable 'relative-tests.exe'
    }
    foreach ($invalidDirectory in @($null, 'relative-runtime')) {
        [Environment]::SetEnvironmentVariable('LEILA_NATIVE_AGILITY_DIRECTORY', $invalidDirectory, 'Process')
        Assert-DeploymentRefusal "missing or relative installed runtime path '$invalidDirectory' is rejected" 'requires absolute executable and installed runtime paths' {
            Initialize-NativeTestRuntime -Executable $executable
        }
    }
    $env:LEILA_NATIVE_AGILITY_DIRECTORY = $sourceDirectory

    if ($IsWindows) {
        # Windows considers these rooted, but they still depend on the current
        # drive/directory and must fail the fully-qualified-path contract.
        foreach ($invalidExecutable in @('C:relative-tests.exe', '\relative-tests.exe')) {
            Assert-DeploymentRefusal "Windows partially qualified executable '$invalidExecutable' is rejected" 'requires absolute executable and installed runtime paths' {
                Initialize-NativeTestRuntime -Executable $invalidExecutable
            }
            $windowsPathChecks++
        }
        foreach ($invalidDirectory in @('C:relative-runtime', '\relative-runtime')) {
            $env:LEILA_NATIVE_AGILITY_DIRECTORY = $invalidDirectory
            Assert-DeploymentRefusal "Windows partially qualified runtime '$invalidDirectory' is rejected" 'requires absolute executable and installed runtime paths' {
                Initialize-NativeTestRuntime -Executable $executable
            }
            $windowsPathChecks++
        }
    } else {
        Write-Host 'Windows drive-relative and root-relative cases require Windows; 4 platform-specific checks were not executed.'
    }

    Write-Host "Runtime deployment checks passed: $checks. Windows-specific path checks: $windowsPathChecks. Native DLLs loaded: 0. Native tests executed: 0."
} finally {
    foreach ($name in $controls) { [Environment]::SetEnvironmentVariable($name, $original[$name], 'Process') }
    if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary -Recurse -Force }
}

#Requires -Version 7.0
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$PackageDirectory)

# Portable integrity/extraction tests using the actual pinned NuGet archives.
# This does not load a Windows DLL or qualify a native runtime/test execution.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'install-native-warp.ps1') -PackageDirectory $PackageDirectory
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('leila-runtime-installer-test-' + [guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($temporary)
$checks = 0
function Assert-InstallerCheck {
    param([bool]$Condition, [string]$Name)
    if (-not $Condition) { throw "Installer test failed: $Name" }
    $script:checks++
    Write-Host "PASS: $Name"
}
function Assert-InstallerRefusal {
    param([string]$Name, [string]$Message, [scriptblock]$Action)
    $caught = $null
    try { & $Action } catch { $caught = [string]$_ }
    Assert-InstallerCheck ($null -ne $caught -and $caught.Contains($Message)) $Name
}
try {
    foreach ($name in @('Warp', 'Agility')) {
        $spec = Get-NativeRuntimePackage $name
        $archive = Join-Path $PackageDirectory $spec.filename
        $destination = Join-Path $temporary $name
        Expand-PinnedNativeRuntimePackage -Name $name -PackagePath $archive -StagingDirectory $destination
        $actual = @(Get-ChildItem -LiteralPath $destination -File)
        Assert-InstallerCheck ($actual.Count -eq $spec.files.Count -and @($actual | Where-Object Extension -eq '.pdb').Count -eq 0) "$name extracts only the reviewed DLLs and notices"
        foreach ($file in $spec.files | Where-Object { $_.sha256 }) {
            Assert-NativeRuntimeHash -Path (Join-Path $destination $file.name) -Expected $file.sha256
            Assert-InstallerCheck $true "$name $($file.name) matches the separately pinned DLL hash"
        }
    }

    $warp = Get-NativeRuntimePackage Warp
    $corruptPackage = Join-Path $temporary 'corrupt.nupkg'
    Copy-Item -LiteralPath (Join-Path $PackageDirectory $warp.filename) -Destination $corruptPackage
    [IO.File]::AppendAllText($corruptPackage, 'changed archive bytes')
    $rejectedOutput = Join-Path $temporary 'must-not-extract'
    Assert-InstallerRefusal 'changed archive bytes are rejected before extraction' 'SHA256 mismatch' {
        Expand-PinnedNativeRuntimePackage -Name Warp -PackagePath $corruptPackage -StagingDirectory $rejectedOutput
    }
    Assert-InstallerCheck (-not (Test-Path -LiteralPath $rejectedOutput)) 'rejected package does not create an extracted runtime'
    Assert-InstallerRefusal 'another valid Microsoft package cannot satisfy the pin' 'SHA256 mismatch' {
        Expand-PinnedNativeRuntimePackage -Name Agility -PackagePath (Join-Path $PackageDirectory $warp.filename) -StagingDirectory $rejectedOutput
    }
    Assert-InstallerRefusal 'missing package fails explicitly' 'file is missing' {
        Expand-PinnedNativeRuntimePackage -Name Warp -PackagePath (Join-Path $temporary 'absent.nupkg') -StagingDirectory $rejectedOutput
    }
    $dll = Join-Path $temporary 'Warp/d3d10warp.dll'
    [IO.File]::AppendAllText($dll, 'changed DLL bytes')
    Assert-InstallerRefusal 'changed extracted DLL is rejected' 'SHA256 mismatch' {
        Assert-NativeRuntimeHash -Path $dll -Expected $warp.files[0].sha256
    }

    $windows = Join-Path $temporary 'Windows'
    Assert-InstallerRefusal 'Windows directory itself is refused' 'must not be installed into the Windows directory' {
        Assert-NativeRuntimeOutputPath -Path $windows -WindowsDirectory $windows
    }
    Assert-InstallerRefusal 'Windows child directories are refused' 'must not be installed into the Windows directory' {
        Assert-NativeRuntimeOutputPath -Path (Join-Path $windows 'System32/WARP') -WindowsDirectory $windows
    }
    $safe = Join-Path $temporary 'Windows-not-the-system-directory'
    Assert-InstallerCheck ((Assert-NativeRuntimeOutputPath -Path $safe -WindowsDirectory $windows) -eq $safe) 'a separate CI directory is accepted'
    [void][IO.Directory]::CreateDirectory($windows)
    $link = Join-Path $temporary 'redirected'
    New-Item -ItemType $(if ($IsWindows) { 'Junction' } else { 'SymbolicLink' }) -Path $link -Target $windows | Out-Null
    Assert-InstallerRefusal 'a reparse-point ancestor cannot redirect installation' 'reparse-point ancestor' {
        Assert-NativeRuntimeOutputPath -Path (Join-Path $link 'WARP') -WindowsDirectory $windows
    }
    Remove-Item -LiteralPath $link -Force
    if (-not $IsWindows) {
        Assert-InstallerRefusal 'non-Windows installation cannot claim native verification' 'require Windows on native x64' {
            Install-NativeWarpRuntime -OutputDirectory (Join-Path $temporary 'native') -PackageDirectory $PackageDirectory
        }
    }
    Write-Host "Installer integrity checks passed: $checks. Native runtimes loaded: 0. Native tests executed: 0."
} finally {
    if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary -Recurse -Force }
}

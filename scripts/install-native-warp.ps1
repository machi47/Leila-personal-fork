#Requires -Version 7.0
[CmdletBinding()]
param(
    [string]$OutputDirectory,
    # Optional offline cache. Every package and extracted DLL retains its fixed hash check.
    [string]$PackageDirectory
)

# CI-only acquisition; this script does not load a runtime or qualify a test.
# Microsoft WARP 1.0.23 requires an explicit full-path LoadLibrary before D3D
# initialization, from a directory different from the application's EXE.
# https://www.nuget.org/packages/Microsoft.Direct3D.WARP/1.0.23
# https://devblogs.microsoft.com/directx/warp-is-now-redistributable-with-your-windows-applications/
# Agility 1.614.1 is the existing engine/scripts/get-d3d12.ps1 pin. Library test
# EXEs must export SDKVersion=614 / SDKPath=.\D3D12\ and receive these exact
# Core + SDKLayers files in their own D3D12 subdirectory before execution.
# https://devblogs.microsoft.com/directx/gettingstarted-dx12agility/
# No Developer Mode changes, Windows DLL replacement, PATH override or fallback.

function Get-NativeRuntimePackage {
    param([Parameter(Mandatory=$true)][ValidateSet('Warp', 'Agility')][string]$Name)
    if ($Name -eq 'Warp') {
        return [pscustomobject]@{
            id = 'Microsoft.Direct3D.WARP'; version = '1.0.23'; directory = 'WARP'
            filename = 'microsoft.direct3d.warp.1.0.23.nupkg'
            sha256 = '700769c2beeea43561f0a0e4337532fbd712be37db8a005ab72f17823f34f3f5'
            files = @(
                @{ entry = 'build/native/bin/x64/d3d10warp.dll'; name = 'd3d10warp.dll'; sha256 = '8b8b327d7c8afad4b0af38a0720b218194947e861d3bf2853bfb79c45d40377d' },
                @{ entry = 'LICENSE.TXT'; name = 'microsoft-warp-license.txt' },
                @{ entry = 'README.md'; name = 'microsoft-warp-readme.md' },
                @{ entry = 'distributable files.txt'; name = 'microsoft-warp-distributable-files.txt' }
            )
        }
    }
    return [pscustomobject]@{
        id = 'Microsoft.Direct3D.D3D12'; version = '1.614.1'; directory = 'D3D12'
        filename = 'microsoft.direct3d.d3d12.1.614.1.nupkg'
        sha256 = '9880aa91602dd51dd6cf7911a2bca7a2323513b15338573cde014b3356eeaff2'
        files = @(
            @{ entry = 'build/native/bin/x64/D3D12Core.dll'; name = 'D3D12Core.dll'; sha256 = '8a23d826b25b4329522ff451cb52b7f2b34d7f2913cfeb878371ce8bd765fe2d' },
            @{ entry = 'build/native/bin/x64/d3d12SDKLayers.dll'; name = 'D3D12SDKLayers.dll'; sha256 = '10a1bb05c914ff8dcea45b50166759edb970677e9458c34a1a99f7e0aee7be87' },
            @{ entry = 'LICENSE.txt'; name = 'microsoft-d3d12-license.txt' },
            @{ entry = 'README.md'; name = 'microsoft-d3d12-readme.md' },
            @{ entry = 'distributable files.txt'; name = 'microsoft-d3d12-distributable-files.txt' }
        )
    }
}

function Assert-NativeRuntimeHash {
    param([Parameter(Mandatory=$true)][string]$Path, [Parameter(Mandatory=$true)][string]$Expected)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Required native runtime file is missing: $Path" }
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
    if ($actual -cne $Expected) { throw "Native runtime SHA256 mismatch: $Path; expected $Expected; observed $actual" }
}

function Assert-NativeRuntimeOutputPath {
    param([Parameter(Mandatory=$true)][string]$Path, [string]$WindowsDirectory)
    if ([string]::IsNullOrWhiteSpace($Path)) { throw 'OutputDirectory must be a dedicated CI runtime directory.' }
    $full = [IO.Path]::GetFullPath($Path)
    if ($WindowsDirectory) {
        $windows = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($WindowsDirectory))
        if ($full.Equals($windows, [StringComparison]::OrdinalIgnoreCase) -or
            $full.StartsWith($windows + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'Native test runtimes must not be installed into the Windows directory.'
        }
    }
    # Do not allow a junction/symlink to turn the dedicated destination into a system directory.
    for ($parent = $full; $parent; $parent = [IO.Path]::GetDirectoryName($parent)) {
        if (Test-Path -LiteralPath $parent) {
            $item = Get-Item -LiteralPath $parent -Force -ErrorAction Stop
            if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw "Native runtime destination has a reparse-point ancestor: $parent"
            }
        }
    }
    return $full
}

function Expand-PinnedNativeRuntimePackage {
    param(
        [Parameter(Mandatory=$true)][ValidateSet('Warp', 'Agility')][string]$Name,
        [Parameter(Mandatory=$true)][string]$PackagePath,
        [Parameter(Mandatory=$true)][string]$StagingDirectory
    )
    $spec = Get-NativeRuntimePackage $Name
    Assert-NativeRuntimeHash -Path $PackagePath -Expected $spec.sha256
    [void][IO.Directory]::CreateDirectory($StagingDirectory)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead([IO.Path]::GetFullPath($PackagePath))
    try {
        foreach ($file in $spec.files) {
            $entries = @($zip.Entries | Where-Object { $_.FullName -ceq $file.entry })
            if ($entries.Count -ne 1) { throw "Pinned package has no unique expected entry: $($file.entry)" }
            $destination = Join-Path $StagingDirectory $file.name
            # Names are constants above; archive entry names are never interpreted as output paths.
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0], $destination, $true)
            if ($file.sha256) { Assert-NativeRuntimeHash -Path $destination -Expected $file.sha256 }
        }
    } finally { $zip.Dispose() }
}

function Install-NativeWarpRuntime {
    [CmdletBinding()]
    param([Parameter(Mandatory=$true)][string]$OutputDirectory, [string]$PackageDirectory)
    $ErrorActionPreference = 'Stop'
    if (-not $IsWindows -or [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64' -or
        [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -ne 'X64') {
        throw 'Pinned native test runtimes require Windows on native x64, including an x64 PowerShell process; ARM64 emulation is not supported.'
    }
    $root = Assert-NativeRuntimeOutputPath -Path $OutputDirectory -WindowsDirectory ([Environment]::GetFolderPath('Windows'))
    foreach ($child in @('WARP', 'D3D12')) {
        [void](Assert-NativeRuntimeOutputPath -Path (Join-Path $root $child) -WindowsDirectory ([Environment]::GetFolderPath('Windows')))
    }
    [void][IO.Directory]::CreateDirectory($root)
    $staging = Join-Path $root ('.runtime-install-' + [guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($staging)
    $installed = [Collections.Generic.List[object]]::new()
    try {
        foreach ($name in @('Warp', 'Agility')) {
            $spec = Get-NativeRuntimePackage $name
            $url = 'https://api.nuget.org/v3-flatcontainer/{0}/{1}/{2}' -f $spec.id.ToLowerInvariant(), $spec.version, $spec.filename
            $package = if ($PackageDirectory) { Join-Path $PackageDirectory $spec.filename } else { Join-Path $staging $spec.filename }
            if (-not $PackageDirectory) {
                Write-Host "Downloading pinned $($spec.id) $($spec.version) from nuget.org"
                Invoke-WebRequest -Uri $url -OutFile $package -TimeoutSec 120
            }
            $expanded = Join-Path $staging $spec.directory
            Expand-PinnedNativeRuntimePackage -Name $name -PackagePath $package -StagingDirectory $expanded
            $files = [Collections.Generic.List[object]]::new()
            foreach ($file in $spec.files | Where-Object { $_.sha256 }) {
                $path = Join-Path $expanded $file.name
                $signature = Get-AuthenticodeSignature -LiteralPath $path
                if ($signature.Status -ne 'Valid' -or
                    $signature.SignerCertificate.Subject -notmatch '(^|,\s*)CN=Microsoft Corporation(,|$)') {
                    throw "Pinned runtime is not validly signed by Microsoft: $path; status=$($signature.Status)"
                }
                $files.Add([pscustomobject]@{
                    name = $file.name; sha256 = $file.sha256; bytes = (Get-Item -LiteralPath $path).Length
                    version = (Get-Item -LiteralPath $path).VersionInfo.FileVersion
                    signatureStatus = [string]$signature.Status; signer = $signature.SignerCertificate.Subject
                })
            }
            $installed.Add([pscustomobject]@{
                id = $spec.id; version = $spec.version; packageUrl = $url; packageSha256 = $spec.sha256
                directory = Join-Path $root $spec.directory; files = @($files)
            })
        }
        # Publish only after BOTH packages and every runtime signature have passed.
        foreach ($name in @('Warp', 'Agility')) {
            $spec = Get-NativeRuntimePackage $name
            $destination = Join-Path $root $spec.directory
            [void][IO.Directory]::CreateDirectory($destination)
            foreach ($file in $spec.files) {
                Move-Item -LiteralPath (Join-Path (Join-Path $staging $spec.directory) $file.name) -Destination (Join-Path $destination $file.name) -Force
            }
        }
        $warp = Get-NativeRuntimePackage Warp
        $agility = Get-NativeRuntimePackage Agility
        $receipt = [pscustomobject]@{
            schema = 1; kind = 'ci-native-runtime-installation'; status = 'installed'
            sourceCommit = $env:GITHUB_SHA; architecture = 'x64'
            receiptPath = Join-Path $root 'native-runtime.json'
            warp = [pscustomobject]@{
                dllPath = Join-Path $root 'WARP/d3d10warp.dll'; dllSha256 = $warp.files[0].sha256
                packageVersion = $warp.version; packageSha256 = $warp.sha256
            }
            agility = [pscustomobject]@{
                directory = Join-Path $root 'D3D12'; sdkVersion = 614
                coreSha256 = $agility.files[0].sha256; layersSha256 = $agility.files[1].sha256
                packageVersion = $agility.version; packageSha256 = $agility.sha256
            }
            runtimeLoaded = $false; nativeTestsExecuted = 0; runtimes = @($installed)
        }
        $temporaryReceipt = Join-Path $staging 'native-runtime.json'
        $receipt | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $temporaryReceipt -Encoding utf8
        Move-Item -LiteralPath $temporaryReceipt -Destination $receipt.receiptPath -Force
        Write-Host "Pinned runtimes installed; runtime loading and SM6.6 qualification remain required. WARP: $($receipt.warp.dllPath)"
        return $receipt
    } finally {
        if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    }
}

if ($MyInvocation.InvocationName -ne '.') {
    if (-not $OutputDirectory) { throw 'OutputDirectory is required.' }
    Install-NativeWarpRuntime -OutputDirectory $OutputDirectory -PackageDirectory $PackageDirectory
}

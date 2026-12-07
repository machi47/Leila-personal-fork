#Requires -Version 5.1
<#
Build one immutable revision with private portable tools and caches. Microsoft
Build Tools/SDKs are registered Windows components: see docs/LOCAL-BUILD.md.
The bootstrap downloads this file at the same immutable SourceCommit, verifies
its SHA-256, saves it as <BuildRoot>\build-local.ps1, and invokes it normally.
#>
[CmdletBinding(DefaultParameterSetName = 'Build')]
param(
    [Parameter(Mandatory = $true, ParameterSetName = 'Build')]
    [ValidatePattern('^[0-9a-fA-F]{40}$')]
    [string]$SourceCommit,
    [string]$BuildRoot = 'D:\Games\GTA6\Leila-build',
    [Parameter(ParameterSetName = 'Build')]
    [ValidateRange(1, 32)]
    [int]$Jobs = 8,
    [Parameter(ParameterSetName = 'Build')]
    [switch]$NoOpenExplorer,
    [Parameter(Mandatory = $true, ParameterSetName = 'Cleanup')]
    [switch]$Cleanup
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$script:ExitCode = 1
$script:Repository = 'https://github.com/machi47/Leila-personal-fork.git'
$script:OwnerName = 'Leila-personal-fork-local-builder-v1'
$script:VsBootstrapUrl = 'https://aka.ms/vs/17/release/vs_buildtools.exe'
$script:VsReceipt = $null

function Write-JsonFile {
    param([string]$Path, [object]$Value)
    $temporary = "$Path.new"
    $Value | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $temporary -Encoding UTF8
    Move-Item -LiteralPath $temporary -Destination $Path -Force
}

function Get-NormalPath {
    param([string]$Path)
    return [IO.Path]::GetFullPath($Path).TrimEnd('\')
}

function Assert-PlainDirectoryPath {
    param([string]$Path)
    $current = $Path
    while ($current) {
        if (Test-Path -LiteralPath $current) {
            $item = Get-Item -LiteralPath $current -Force
            if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw "Build paths must be ordinary directories, without junctions or symbolic links: $current"
            }
        }
        $parent = [IO.Directory]::GetParent($current)
        $current = if ($parent) { $parent.FullName } else { $null }
    }
}

function Assert-MicrosoftSignature {
    param([string]$Path)
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne 'Valid' -or -not $signature.SignerCertificate -or
        $signature.SignerCertificate.Subject -notmatch '(?:^|,\s*)O=Microsoft Corporation(?:,|$)') {
        throw "Microsoft signature validation failed for $Path (status: $($signature.Status)). Nothing will be installed."
    }
}

function Get-VerifiedDownload {
    param([string]$Url, [string]$Name, [string]$Sha256, [switch]$MicrosoftSigned)
    if (-not $Url.StartsWith('https://', [StringComparison]::OrdinalIgnoreCase)) { throw 'HTTPS download required.' }
    $destination = Join-Path $script:Downloads $Name
    $valid = Test-Path -LiteralPath $destination -PathType Leaf
    if ($valid -and $Sha256) { $valid = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash -ieq $Sha256 }
    if (-not $valid) {
        $temporary = "$destination.partial"
        Write-Host "Downloading $Name"
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $temporary -TimeoutSec 600
            if ($Sha256 -and (Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash -ine $Sha256) {
                throw "SHA-256 verification failed: $Name"
            }
            if ($MicrosoftSigned) { Assert-MicrosoftSignature $temporary }
            Move-Item -LiteralPath $temporary -Destination $destination -Force
        } finally {
            if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary -Force }
        }
    }
    if ($MicrosoftSigned) { Assert-MicrosoftSignature $destination }
    return $destination
}

function Expand-PrivateTool {
    param([string]$Archive, [string]$Directory, [string]$Sha256)
    Assert-PlainDirectoryPath $Directory
    $marker = Join-Path $Directory '.archive-sha256'
    if ((Test-Path -LiteralPath $marker) -and (Get-Content -LiteralPath $marker -Raw).Trim() -ieq $Sha256) { return }
    # This path is reserved inside the already claimed builder root. Recover
    # interrupted extraction without touching any user-installed tool folder.
    if (Test-Path -LiteralPath $Directory) { Remove-Item -LiteralPath $Directory -Recurse -Force }
    New-Item -ItemType Directory -Path $Directory -Force | Out-Null
    Expand-Archive -LiteralPath $Archive -DestinationPath $Directory -Force
    Set-Content -LiteralPath $marker -Value $Sha256 -Encoding ASCII
}

function Invoke-CheckedNative {
    param([string]$File, [string[]]$Arguments = @(), [switch]$Capture)
    # Windows PowerShell treats native stderr as ErrorRecord objects when
    # redirected, even for successful commands such as Git and Rustup.
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        if ($Capture) { $lines = @(& $File @Arguments 2>&1) }
        else { & $File @Arguments 2>&1 | ForEach-Object { Write-Host ([string]$_) } }
        $code = $LASTEXITCODE
    } finally { $ErrorActionPreference = $previousPreference }
    if ($code -ne 0) {
        if ($Capture) { $lines | ForEach-Object { Write-Host ([string]$_) } }
        throw "Command failed with exit code ${code}: $File $($Arguments -join ' ')"
    }
    if ($Capture) { return @($lines | ForEach-Object { [string]$_ }) }
}

function Get-VsInstances {
    $json = Invoke-CheckedNative $script:VsWhere @('-all', '-products', '*', '-format', 'json', '-utf8') -Capture
    return @(($json -join "`n") | ConvertFrom-Json)
}

function Get-VsEnvironment {
    param([object]$Instance)
    $developerCommand = Join-Path ([string]$Instance.installationPath) 'Common7\Tools\VsDevCmd.bat'
    if (-not (Test-Path -LiteralPath $developerCommand -PathType Leaf)) { return $null }
    if ($developerCommand -match '[%\r\n"!]') { throw "Unsupported command-script characters in Visual Studio path: $developerCommand" }
    $commandFile = Join-Path $script:Temp 'vs-environment.cmd'
    @('@echo off', "call `"$developerCommand`" -no_logo -arch=x64 -host_arch=x64 >nul", 'if errorlevel 1 exit /b %errorlevel%', 'set') |
        Set-Content -LiteralPath $commandFile -Encoding Default
    try { $lines = Invoke-CheckedNative $env:ComSpec @('/d', '/c', $commandFile) -Capture }
    catch { Write-Host "Skipping incomplete toolchain at $($Instance.installationPath): $($_.Exception.Message)"; return $null }
    $result = @{}
    foreach ($line in $lines) {
        if ($line -match '^([^=]+)=(.*)$') { $result[$matches[1]] = $matches[2] }
    }
    if (-not $result.ContainsKey('VCToolsInstallDir') -or -not $result.ContainsKey('WindowsSdkDir') -or -not $result.ContainsKey('WindowsSDKVersion')) { return $null }
    $vc = [string]$result['VCToolsInstallDir']
    $sdk = [string]$result['WindowsSdkDir']
    $version = ([string]$result['WindowsSDKVersion']).TrimEnd('\')
    $required = @(
        (Join-Path $vc 'bin\Hostx64\x64\cl.exe'), (Join-Path $vc 'bin\Hostx64\x64\link.exe'),
        (Join-Path $vc 'lib\x64\libcmt.lib'), (Join-Path $vc 'lib\x64\delayimp.lib'),
        (Join-Path $sdk "Lib\$version\um\x64\kernel32.lib"), (Join-Path $sdk "Lib\$version\ucrt\x64\ucrt.lib"),
        (Join-Path $sdk "Include\$version\um\Windows.h"), (Join-Path $sdk "bin\$version\x64\rc.exe")
    )
    foreach ($file in $required) { if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return $null } }
    return $result
}

function Save-VsReceipt { Write-JsonFile $script:VsReceiptPath $script:VsReceipt }

function Invoke-VsInstaller {
    param([string]$Installer, [string]$Action, [string]$InstallPath)
    Assert-MicrosoftSignature $Installer
    if ($InstallPath -match '["\r\n]') { throw 'Invalid Visual Studio installation path.' }
    $arguments = @()
    if ($Action) { $arguments += $Action }
    $arguments += @('--installPath', ('"' + $InstallPath + '"'), '--passive', '--norestart', '--wait')
    if ($Action -ne 'uninstall') {
        $arguments += @('--nickname', 'LeilaBuild', '--add', 'Microsoft.VisualStudio.Workload.VCTools',
            '--add', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
            '--add', 'Microsoft.VisualStudio.Component.Windows11SDK.26100', '--addProductLang', 'en-US')
    }
    Write-Host "Windows will request administrator permission for the Microsoft Build Tools $Action operation."
    $process = Start-Process -FilePath $Installer -ArgumentList ($arguments -join ' ') -Verb RunAs -Wait -PassThru
    return [int]$process.ExitCode
}

function Ensure-Compiler {
    $instances = @(Get-VsInstances)
    $ownedPath = Join-Path $script:Tools 'vs2022'
    if (Test-Path -LiteralPath $script:VsReceiptPath) {
        $script:VsReceipt = Get-Content -LiteralPath $script:VsReceiptPath -Raw | ConvertFrom-Json
        if ($script:VsReceipt.owner -ne $script:OwnerName -or (Get-NormalPath $script:VsReceipt.installPath) -ine $ownedPath) { throw 'Invalid Visual Studio ownership receipt.' }
        if ($script:VsReceipt.status -eq 'uninstalled') {
            if ((Test-Path -LiteralPath $ownedPath) -or @($instances | Where-Object { (Get-NormalPath $_.installationPath) -ieq $ownedPath }).Count) {
                throw 'A different installation or files now occupy the previously cleaned compiler path; refusing to adopt them.'
            }
            $script:VsReceipt = $null
        }
        if ($script:VsReceipt -and $script:VsReceipt.status -eq 'reboot-required') {
            $boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.ToUniversalTime()
            if ($boot -le [DateTime]::Parse($script:VsReceipt.attemptUtc).ToUniversalTime()) {
                Write-Host 'Microsoft Build Tools requires a Windows restart. Restart when convenient, then run the same build command again.'
                $script:ExitCode = 3010
                return $null
            }
        }
    }
    foreach ($instance in @($instances | Sort-Object installationVersion -Descending)) {
        if (-not $instance.isComplete -or -not $instance.isLaunchable) { continue }
        $environment = Get-VsEnvironment $instance
        if ($environment) {
            Write-Host "Using existing C++ tools: $($instance.installationPath)"
            if ($script:VsReceipt -and (Get-NormalPath $instance.installationPath) -ieq $ownedPath) {
                if (($script:VsReceipt.previousInstanceIds -contains $instance.instanceId) -or
                    ($script:VsReceipt.instanceId -and $script:VsReceipt.instanceId -ne $instance.instanceId)) {
                    throw 'The compiler installation identity changed; refusing to adopt ownership of a different instance.'
                }
                $script:VsReceipt.instanceId = [string]$instance.instanceId
                $script:VsReceipt.status = 'installed'
                Save-VsReceipt
            }
            $script:CompilerInstance = $instance
            return $environment
        }
    }
    $collision = @($instances | Where-Object {
        $_.productId -eq 'Microsoft.VisualStudio.Product.BuildTools' -and
        $_.channelId -eq 'VisualStudio.17.Release' -and
        (-not $script:VsReceipt -or (Get-NormalPath $_.installationPath) -ine $ownedPath)
    })
    if ($collision.Count) {
        throw "An existing Build Tools 2022 Release instance is incomplete for this build: $($collision[0].installationPath). This helper will not modify it or install a conflicting duplicate. Complete its C++/SDK components yourself, or build in Windows Sandbox."
    }
    if (-not $script:VsReceipt) {
        if ((Test-Path -LiteralPath $ownedPath) -or @($instances | Where-Object { (Get-NormalPath $_.installationPath) -ieq $ownedPath }).Count) {
            throw 'The proposed private Visual Studio path already exists without a builder ownership receipt.'
        }
        $script:VsReceipt = [pscustomobject][ordered]@{
            owner = $script:OwnerName; installPath = $ownedPath; instanceId = $null;
            status = 'installation-planned'; attemptUtc = [DateTime]::UtcNow.ToString('o');
            previousInstanceIds = @($instances | ForEach-Object { $_.instanceId });
            bootstrapUrl = $script:VsBootstrapUrl; bootstrapSha256 = $null
        }
        Save-VsReceipt # Must exist before the installer can change Windows.
    }
    Write-Host 'Installing Microsoft C++ Build Tools and the Windows SDK. Shared Windows components also use system locations.'
    $installer = Get-VerifiedDownload $script:VsBootstrapUrl 'vs_buildtools.exe' -MicrosoftSigned
    $script:VsReceipt.bootstrapSha256 = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
    $script:VsReceipt.attemptUtc = [DateTime]::UtcNow.ToString('o')
    $script:VsReceipt.status = 'installation-started'
    Save-VsReceipt
    $code = Invoke-VsInstaller $installer '' $ownedPath
    if ($code -eq 3010 -or $code -eq 1641) {
        $script:VsReceipt.status = 'reboot-required'; Save-VsReceipt
        Write-Host 'Build Tools installation succeeded and requires a restart. No restart was requested by this helper. Restart Windows, then rerun the same command.'
        $script:ExitCode = 3010
        return $null
    }
    if ($code -ne 0) { $script:VsReceipt.status = "installation-failed-$code"; Save-VsReceipt; throw "Microsoft Build Tools installation returned $code. Installer logs are under the Windows temporary directory." }
    $created = @(Get-VsInstances | Where-Object { (Get-NormalPath $_.installationPath) -ieq $ownedPath })
    if ($created.Count -ne 1) { throw 'Installer completed, but the requested Build Tools instance could not be identified.' }
    if ($script:VsReceipt.previousInstanceIds -contains $created[0].instanceId) { throw 'The installer identified a pre-existing Visual Studio instance; refusing ownership.' }
    $script:VsReceipt.instanceId = [string]$created[0].instanceId
    $script:VsReceipt.status = 'installed'; Save-VsReceipt
    $environment = Get-VsEnvironment $created[0]
    if (-not $environment) { throw 'The newly installed instance still lacks a usable x64 compiler or Windows SDK. See the build and installer logs.' }
    $script:CompilerInstance = $created[0]
    return $environment
}

function Invoke-LocalCleanup {
    if (Test-Path -LiteralPath $script:VsReceiptPath) {
        $receipt = Get-Content -LiteralPath $script:VsReceiptPath -Raw | ConvertFrom-Json
        $expected = Join-Path $script:Tools 'vs2022'
        if ($receipt.owner -ne $script:OwnerName -or (Get-NormalPath $receipt.installPath) -ine $expected) { throw 'Invalid ownership receipt; no cleanup performed.' }
        $completedUninstallReboot = $false
        if ($receipt.status -eq 'uninstall-reboot-required') {
            $boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.ToUniversalTime()
            if ($boot -le [DateTime]::Parse($receipt.attemptUtc).ToUniversalTime()) {
                Write-Host 'Restart Windows to complete the Microsoft uninstall, then run cleanup.ps1 again.'
                $script:ExitCode = 3010; return
            }
            $completedUninstallReboot = $true
        }
        $owned = @(Get-VsInstances | Where-Object { (Get-NormalPath $_.installationPath) -ieq $expected })
        if ($owned.Count) {
            if ($owned.Count -ne 1 -or ($receipt.previousInstanceIds -contains $owned[0].instanceId) -or
                ($receipt.instanceId -and $receipt.instanceId -ne $owned[0].instanceId)) { throw 'Visual Studio ownership cannot be confirmed; no uninstall performed.' }
            $installer = Get-VerifiedDownload $script:VsBootstrapUrl 'vs_buildtools.exe' -MicrosoftSigned
            $code = Invoke-VsInstaller $installer 'uninstall' $expected
            if ($code -eq 3010 -or $code -eq 1641) {
                $receipt.status = 'uninstall-reboot-required'
                $receipt.attemptUtc = [DateTime]::UtcNow.ToString('o')
                Write-JsonFile $script:VsReceiptPath $receipt
                Write-Host 'Microsoft requests a restart to finish uninstalling. Restart Windows, then rerun cleanup.ps1; files have been preserved.'
                $script:ExitCode = 3010; return
            }
            if ($code -ne 0) { throw "Scoped Build Tools uninstall failed with exit code $code; files have been preserved." }
            if (@(Get-VsInstances | Where-Object { (Get-NormalPath $_.installationPath) -ieq $expected }).Count) { throw 'The Build Tools instance is still registered; files have been preserved.' }
        } elseif ((Test-Path -LiteralPath $expected) -and $receipt.status -ne 'uninstalled' -and -not $completedUninstallReboot) {
            throw 'Build Tools files exist but the instance is not discoverable. Use the Microsoft Visual Studio Installer to resolve the partial installation, then rerun cleanup. No files removed.'
        }
        $receipt.status = 'uninstalled'
        Write-JsonFile $script:VsReceiptPath $receipt
    }
    # Only these reserved directories belong to the builder. Preserve output,
    # logs, ownership/install receipts, and the helper/cleanup scripts.
    foreach ($name in @('source', 'cargo', 'rustup', 'cache', 'temp', 'tools', 'downloads')) {
        $path = Join-Path $script:Root $name
        Assert-PlainDirectoryPath $path
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Recurse -Force }
    }
    Write-Host "Build tools and caches removed. Executables, logs and receipts remain in $script:Root. Shared Microsoft SDK/installer components may remain in Windows."
    $script:ExitCode = 0
}

function Invoke-LocalBuild {
    $gitHash = 'e9a9cad9be796c049d2bf709aadb728d85615011675b8e0c67548bda66f30d28'
    $nodeHash = '7f8cb5585b380e593928948c25f94dedea987f5f5a8d51fbbf3b2a1511cc8772'
    $pythonHash = '90905e64a840557d8c1bc4f5b74db3d7ee85e3ffb217611cac1c7813acea4159'
    $rustupHash = '38027d51d69a5d05493627a0634dbea52d6cd793c8f072d2373d3f4163eec7db'
    $gitDirectory = Join-Path $script:Tools 'mingit-2.56.1.2'
    $nodeDirectory = Join-Path $script:Tools 'node-24.23.0'
    $pythonDirectory = Join-Path $script:Tools 'python-3.14.10'
    $gitArchive = Get-VerifiedDownload 'https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/MinGit-2.56.1.2-64-bit.zip' 'mingit.zip' $gitHash
    Expand-PrivateTool $gitArchive $gitDirectory $gitHash
    $nodeArchive = Get-VerifiedDownload 'https://nodejs.org/dist/v24.23.0/node-v24.23.0-win-x64.zip' 'node.zip' $nodeHash
    Expand-PrivateTool $nodeArchive $nodeDirectory $nodeHash
    $pythonArchive = Get-VerifiedDownload 'https://www.python.org/ftp/python/3.14.10/python-3.14.10-embed-amd64.zip' 'python.zip' $pythonHash
    Expand-PrivateTool $pythonArchive $pythonDirectory $pythonHash
    $rustupDownload = Get-VerifiedDownload 'https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-pc-windows-msvc/rustup-init.exe' 'rustup-1.29.3.exe' $rustupHash
    $rustupDirectory = Join-Path $script:Tools 'rustup-1.29.3'
    Assert-PlainDirectoryPath $rustupDirectory
    New-Item -ItemType Directory -Path $rustupDirectory -Force | Out-Null
    $rustup = Join-Path $rustupDirectory 'rustup.exe'
    Copy-Item -LiteralPath $rustupDownload -Destination $rustup -Force
    $git = Join-Path $gitDirectory 'cmd\git.exe'
    $nodeBin = Join-Path $nodeDirectory 'node-v24.23.0-win-x64'
    $portablePath = "$rustupDirectory;$nodeBin;$pythonDirectory;$(Join-Path $gitDirectory 'cmd')"
    $env:PATH = "$portablePath;$env:PATH"
    $env:CARGO_HOME = Join-Path $script:Root 'cargo'
    $env:RUSTUP_HOME = Join-Path $script:Root 'rustup'
    $env:RUSTUP_DIST_SERVER = 'https://static.rust-lang.org'
    $env:RUSTUP_UPDATE_ROOT = 'https://static.rust-lang.org/rustup'
    $env:RUSTUP_TOOLCHAIN = '1.98.1-x86_64-pc-windows-msvc'
    $env:CARGO_BUILD_JOBS = [string]$Jobs
    $env:CARGO_TARGET_DIR = Join-Path $script:Root 'source\target\portable'
    $env:CARGO_REGISTRIES_CRATES_IO_PROTOCOL = 'sparse'
    $env:npm_config_cache = Join-Path $script:Root 'cache\npm'
    $env:npm_config_userconfig = Join-Path $script:Root 'state\npmrc'
    Set-Content -LiteralPath $env:npm_config_userconfig -Value '' -Encoding ASCII
    $env:GIT_CONFIG_NOSYSTEM = '1'
    $env:GIT_CONFIG_GLOBAL = Join-Path $script:Root 'state\gitconfig'
    $env:GIT_TERMINAL_PROMPT = '0'
    @('[core]', '  autocrlf = false', '  longpaths = true', '[commit]', '  gpgSign = false', '[user]', '  name = Leila local build', '  email = leila@localhost') |
        Set-Content -LiteralPath $env:GIT_CONFIG_GLOBAL -Encoding ASCII
    foreach ($name in @('RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS', 'RUSTC', 'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER',
        'CARGO_BUILD_TARGET', 'CARGO_BUILD_RUSTC', 'CARGO_BUILD_RUSTFLAGS', 'CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER',
        'CC', 'CXX', 'AR', 'CFLAGS', 'CXXFLAGS', 'RING_PREGENERATE_ASM', 'LEILA_PREPARED_SOURCE', 'LEILA_BUILD_NAME')) { [Environment]::SetEnvironmentVariable($name, $null, 'Process') }
    $compilerEnvironment = Ensure-Compiler
    if (-not $compilerEnvironment) { return }
    foreach ($name in $compilerEnvironment.Keys) { [Environment]::SetEnvironmentVariable($name, $compilerEnvironment[$name], 'Process') }
    $env:PATH = "$portablePath;$env:PATH"
    # Use manager mode, never rustup-init installation or self-uninstallation:
    # those register/remove a user-wide Windows uninstall entry.
    Invoke-CheckedNative $rustup @('set', 'auto-self-update', 'disable')
    Invoke-CheckedNative $rustup @('toolchain', 'install', '1.98.1-x86_64-pc-windows-msvc', '--profile', 'minimal', '--no-self-update')
    $cargo = (Invoke-CheckedNative $rustup @('which', '--toolchain', '1.98.1-x86_64-pc-windows-msvc', 'cargo') -Capture | Select-Object -Last 1).Trim()
    if (-not (Test-Path -LiteralPath $cargo -PathType Leaf) -or -not $cargo.StartsWith($env:RUSTUP_HOME + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'Rustup did not return the private Cargo toolchain.' }
    $env:PATH = "$(Split-Path -Parent $cargo);$env:PATH"
    # The supplied build scripts invoke npm by name. Alias it to the Windows
    # command wrapper so npm.ps1 does not require an execution-policy change.
    Set-Alias -Name npm -Value (Join-Path $nodeBin 'npm.cmd') -Scope Script
    $versions = [ordered]@{
        git = (Invoke-CheckedNative $git @('--version') -Capture) -join ' ';
        node = (Invoke-CheckedNative (Join-Path $nodeBin 'node.exe') @('--version') -Capture) -join ' ';
        python = (Invoke-CheckedNative (Join-Path $pythonDirectory 'python.exe') @('--version') -Capture) -join ' ';
        rustup = (Invoke-CheckedNative $rustup @('--version') -Capture) -join ' ';
        rustc = (Invoke-CheckedNative (Join-Path (Split-Path -Parent $cargo) 'rustc.exe') @('--version') -Capture) -join ' '
    }
    if ($versions.rustc -notmatch '^rustc 1\.98\.1\s' -or $versions.node -ne 'v24.23.0') { throw 'Private compiler or Node version did not match its pin.' }
    Write-Host "Building revision $SourceCommit with $Jobs Cargo jobs."
    $source = Join-Path $script:Root 'source'
    Assert-PlainDirectoryPath $source
    if (-not (Test-Path -LiteralPath (Join-Path $source '.git'))) {
        if ((Test-Path -LiteralPath $source) -and @(Get-ChildItem -LiteralPath $source -Force).Count) { throw 'Source directory is not an owned Git checkout.' }
        New-Item -ItemType Directory -Path $source -Force | Out-Null
        Invoke-CheckedNative $git @('-C', $source, 'init', '--quiet')
        Invoke-CheckedNative $git @('-C', $source, 'remote', 'add', 'origin', $script:Repository)
    }
    $origin = (Invoke-CheckedNative $git @('-C', $source, 'remote', 'get-url', 'origin') -Capture) -join ''
    if ($origin -cne $script:Repository) { throw 'The owned source checkout has a different remote; refusing to change it.' }
    $status = @(Invoke-CheckedNative $git @('-C', $source, 'status', '--porcelain', '--untracked-files=normal') -Capture)
    if ($status.Count) { throw 'The source checkout has local edits. Preserve them elsewhere before rerunning; this helper never resets or discards edits.' }
    Invoke-CheckedNative $git @('-C', $source, 'fetch', '--depth', '1', 'origin', $SourceCommit)
    Invoke-CheckedNative $git @('-C', $source, 'checkout', '--detach', $SourceCommit)
    $actualCommit = (Invoke-CheckedNative $git @('-C', $source, 'rev-parse', 'HEAD') -Capture) -join ''
    if ($actualCommit -ine $SourceCommit) { throw 'Checkout revision mismatch.' }
    $buildScript = Join-Path $source 'scripts\build-auto-capture.ps1'
    if (-not (Test-Path -LiteralPath $buildScript -PathType Leaf)) { throw 'This revision does not contain the supported build script.' }
    Push-Location $source
    try { & $buildScript | ForEach-Object { Write-Host $_ } }
    finally { Pop-Location }
    $executable = Join-Path $source 'target\launcher\release\leila.exe'
    if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) { throw 'Build did not produce leila.exe.' }
    $output = Join-Path $script:Root ('output\' + $SourceCommit.ToLowerInvariant())
    Assert-PlainDirectoryPath $output
    New-Item -ItemType Directory -Path $output -Force | Out-Null
    $export = Join-Path $output 'leila.exe'
    Copy-Item -LiteralPath $executable -Destination $export -Force
    $hash = (Get-FileHash -LiteralPath $export -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Value "$hash  leila.exe" -Encoding ASCII
    $manifest = Join-Path $source 'launcher\src-tauri\resources\engine\performance-build.json'
    if (Test-Path -LiteralPath $manifest) { Copy-Item -LiteralPath $manifest -Destination (Join-Path $output 'performance-build.json') -Force }
    Write-JsonFile (Join-Path $output 'local-build.json') ([ordered]@{
        schema = 1; sourceCommit = $actualCommit; executableSha256 = $hash; builtUtc = [DateTime]::UtcNow.ToString('o');
        jobs = $Jobs; tools = $versions; visualStudioInstanceId = $script:CompilerInstance.instanceId;
        visualStudioVersion = $script:CompilerInstance.installationVersion; windowsSdkVersion = $env:WindowsSDKVersion;
        gameValidated = $false; buildLog = $script:LogPath
    })
    Write-Host "Built $export"
    Write-Host "SHA-256: $hash"
    Write-Host "Cleanup: $(Join-Path $script:Root 'cleanup.ps1') (keeps output and logs)."
    $script:ExitCode = 0
    if (-not $NoOpenExplorer) {
        try { Start-Process -FilePath (Join-Path $env:WINDIR 'explorer.exe') -ArgumentList ('/select,"' + $export + '"') | Out-Null }
        catch { Write-Warning "The build succeeded, but Explorer could not be opened: $($_.Exception.Message)" }
    }
}

$savedEnvironment = @{}
Get-ChildItem Env: | ForEach-Object { $savedEnvironment[$_.Name] = $_.Value }
$savedSecurityProtocol = [Net.ServicePointManager]::SecurityProtocol
$savedConsoleEncoding = [Console]::OutputEncoding
$transcribing = $false
$lock = $null
try {
    if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitProcess -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw 'Run this helper in 64-bit Windows PowerShell on an x64 Windows PC.' }
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run the build helper from a normal, non-administrator PowerShell window. Only the Microsoft installer will request elevation.' }
    if ($BuildRoot -notmatch '^[A-Za-z]:\\' -or $BuildRoot -match '[\s%"!&|<>^]') { throw 'BuildRoot must be an absolute local drive path without spaces or command-script metacharacters. The default D:\Games\GTA6\Leila-build is supported.' }
    $script:Root = Get-NormalPath $BuildRoot
    if ($script:Root.Length -le 3) { throw 'A drive root cannot be used as BuildRoot.' }
    Assert-PlainDirectoryPath $script:Root
    $ownerPath = Join-Path $script:Root '.leila-build-owner.json'
    if (Test-Path -LiteralPath $ownerPath) {
        $owner = Get-Content -LiteralPath $ownerPath -Raw | ConvertFrom-Json
        if ($owner.owner -ne $script:OwnerName -or (Get-NormalPath $owner.path) -ine $script:Root) { throw 'This folder is owned by a different operation.' }
    } else {
        if ($Cleanup) { throw 'No builder ownership receipt; refusing cleanup.' }
        if ((Test-Path -LiteralPath $script:Root) -and @(Get-ChildItem -LiteralPath $script:Root -Force | Where-Object { $_.Name -ne 'build-local.ps1' -or $_.PSIsContainer }).Count) { throw 'BuildRoot contains files without an ownership receipt. Use a new empty build folder.' }
        New-Item -ItemType Directory -Path $script:Root -Force | Out-Null
        Write-JsonFile $ownerPath ([ordered]@{ owner = $script:OwnerName; path = $script:Root; createdUtc = [DateTime]::UtcNow.ToString('o') })
    }
    $lock = [IO.File]::Open((Join-Path $script:Root '.build.lock'), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    foreach ($name in @('state', 'logs', 'downloads', 'tools', 'temp', 'cargo', 'rustup', 'cache')) {
        $path = Join-Path $script:Root $name
        Assert-PlainDirectoryPath $path
        New-Item -ItemType Directory -Path $path -Force | Out-Null
    }
    $script:Downloads = Join-Path $script:Root 'downloads'
    $script:Tools = Join-Path $script:Root 'tools'
    $script:Temp = Join-Path $script:Root 'temp'
    $script:VsReceiptPath = Join-Path $script:Root 'state\visual-studio.json'
    $script:LogPath = Join-Path $script:Root ('logs\' + $(if ($Cleanup) { 'cleanup-' } else { 'build-' }) + [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss') + '.log')
    Start-Transcript -LiteralPath $script:LogPath | Out-Null
    $transcribing = $true
    [Net.ServicePointManager]::SecurityProtocol = $savedSecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    [Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)
    $env:TEMP = $script:Temp; $env:TMP = $script:Temp
    $selfCopy = Join-Path $script:Root 'build-local.ps1'
    if ((Get-NormalPath $PSCommandPath) -ine $selfCopy) { Copy-Item -LiteralPath $PSCommandPath -Destination $selfCopy -Force }
    @('#Requires -Version 5.1', '& (Join-Path $PSScriptRoot ''build-local.ps1'') -Cleanup -BuildRoot $PSScriptRoot', 'exit $LASTEXITCODE') |
        Set-Content -LiteralPath (Join-Path $script:Root 'cleanup.ps1') -Encoding UTF8
    $script:VsWhere = Get-VerifiedDownload 'https://github.com/microsoft/vswhere/releases/download/3.1.7/vswhere.exe' 'vswhere-3.1.7.exe' 'c54f3b7c9164ea9a0db8641e81ecdda80c2664ef5a47c4191406f848cc07c662' -MicrosoftSigned
    if ($Cleanup) { Invoke-LocalCleanup } else { Invoke-LocalBuild }
} catch {
    Write-Host "ERROR: $($_.Exception.Message)" -ForegroundColor Red
    Write-Host 'Existing game files and pre-existing development tools were not selected for removal. Build logs and any installation receipt are retained.'
    $script:ExitCode = 1
} finally {
    if ($transcribing) { Stop-Transcript | Out-Null }
    if ($lock) { $lock.Dispose() }
    foreach ($item in @(Get-ChildItem Env:)) { if (-not $savedEnvironment.ContainsKey($item.Name)) { [Environment]::SetEnvironmentVariable($item.Name, $null, 'Process') } }
    foreach ($name in $savedEnvironment.Keys) { [Environment]::SetEnvironmentVariable($name, $savedEnvironment[$name], 'Process') }
    [Net.ServicePointManager]::SecurityProtocol = $savedSecurityProtocol
    [Console]::OutputEncoding = $savedConsoleEncoding
}
exit $script:ExitCode

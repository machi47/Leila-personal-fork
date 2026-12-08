# Standalone native D3D12 experiment. No changes to the installed game.
[CmdletBinding()]
param(
    [string]$OutputRoot = "$env:LOCALAPPDATA\Leila-Research\R7-queue-lab",
    [ValidateRange(2,512)][int]$Lists=128,
    [ValidateRange(64,65536)][int]$Words=4096,
    [ValidateRange(1,256)][int]$Iterations=32,
    [ValidateRange(4,100)][int]$Trials=12,
    [switch]$DebugLayer,
    [switch]$Warp
)
$ErrorActionPreference = 'Stop'
$running = @(Get-Process -Name leila,leila-analysis,game_scarlett_master -ErrorAction SilentlyContinue)
if ($running.Count) { throw 'Existing runtime/game process detected. Finish its work first; do not kill it.' }
$vswhere = Join-Path ([Environment]::GetEnvironmentVariable('ProgramFiles(x86)')) 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path -LiteralPath $vswhere)) { throw 'Existing Visual Studio Build Tools are required.' }
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if ($LASTEXITCODE -ne 0 -or -not $vs) { throw 'MSVC x64 toolchain was not found.' }
$vc = Join-Path ($vs | Select-Object -First 1) 'VC\Auxiliary\Build\vcvars64.bat'
if (-not (Test-Path -LiteralPath $vc)) { throw 'vcvars64.bat not found.' }
$src = Join-Path $PSScriptRoot 'native_queue_lab.cpp'
$dir = Join-Path ([IO.Path]::GetFullPath($OutputRoot)) ([Guid]::NewGuid().ToString('N'))
foreach ($p in @($vc,$src,$dir)) {
    if ($p -match '[\r\n"%&|<>^!]') { throw "Unsupported metacharacters in build path: $p" }
}
New-Item -ItemType Directory -Path $dir -Force | Out-Null
$exe = Join-Path $dir 'queue-lab.exe'
$obj = Join-Path $dir 'queue-lab.obj'
$cmd = Join-Path $dir 'build.cmd'
@(
    '@echo off'
    ('call "' + $vc + '" >nul || exit /b 1')
    ('cl /nologo /std:c++17 /O2 /EHsc /W4 /utf-8 /Fe:"' + $exe + '" /Fo:"' + $obj + '" "' + $src + '" /link d3d12.lib dxgi.lib d3dcompiler.lib')
    'exit /b %errorlevel%'
) | Set-Content -LiteralPath $cmd -Encoding Ascii
$build = Start-Process -FilePath $env:ComSpec -ArgumentList @('/d','/c','build.cmd') -WorkingDirectory $dir -Wait -PassThru -RedirectStandardOutput (Join-Path $dir 'build.log') -RedirectStandardError (Join-Path $dir 'build-errors.log')
if ($build.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $exe)) { throw "Native compilation failed: $dir" }
$arguments = @('--lists',"$Lists",'--words',"$Words",'--iterations',"$Iterations",'--trials',"$Trials")
if ($DebugLayer) { $arguments += '--debug' }
if ($Warp) { $arguments += '--warp' }
$run = Start-Process -FilePath $exe -ArgumentList $arguments -WorkingDirectory $dir -Wait -PassThru -RedirectStandardOutput (Join-Path $dir 'results.csv') -RedirectStandardError (Join-Path $dir 'runtime.log')
[ordered]@{
    sourceSha256=(Get-FileHash -LiteralPath $src -Algorithm SHA256).Hash
    executableSha256=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    arguments=$arguments
    exitCode=$run.ExitCode
    utc=[DateTime]::UtcNow.ToString('o')
} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $dir 'identity.json') -Encoding UTF8
if ($run.ExitCode -ne 0) { throw "Native test failed; preserve evidence: $dir" }
Write-Output $dir

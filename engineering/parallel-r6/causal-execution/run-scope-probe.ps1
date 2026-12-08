#Requires -Version 5.1
[CmdletBinding()]
param([string]$OutputDirectory = (Join-Path $env:LOCALAPPDATA 'Leila-R6-ScopeProbe'),
      [ValidateRange(1,512)][int]$Lists=256,
      [ValidateRange(1,4096)][int]$Rounds=128,
      [ValidateRange(2,100)][int]$Reps=8,
      [switch]$DebugLayer)
$ErrorActionPreference='Stop'
$source=Join-Path $PSScriptRoot 'scope-probe.cpp'
if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw 'Missing scope-probe.cpp' }
$dest=[IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Path $dest -Force | Out-Null
$run=Join-Path $dest ([DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss-fff')+'-'+[Guid]::NewGuid().ToString('N').Substring(0,8))
New-Item -ItemType Directory -Path $run | Out-Null
$exe=Join-Path $run 'scope-probe.exe'
$vswhere=Join-Path ([Environment]::GetEnvironmentVariable('ProgramFiles(x86)')) 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path -LiteralPath $vswhere)) { throw 'VS Build Tools not found. Use the existing Leila native build environment.' }
$vs=(& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1)
if (-not $vs) { throw 'No MSVC x64 build tools detected.' }
$vcvars=Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat'
if (-not (Test-Path -LiteralPath $vcvars)) { throw 'vcvars64.bat missing.' }
# Controlled working directory, no persistent PATH or game changes.
$buildFile=Join-Path $run 'build.cmd'
@"
@echo off
call "$vcvars" >nul
if errorlevel 1 exit /b 1
cd /d "$run"
cl.exe /nologo /std:c++17 /EHsc /O2 /W4 /utf-8 "$source" /Fe:"$exe" /link d3d12.lib dxgi.lib d3dcompiler.lib
exit /b %errorlevel%
"@ | Set-Content -LiteralPath $buildFile -Encoding ASCII
$buildOut=Join-Path $run 'build.stdout.log'
$buildErr=Join-Path $run 'build.stderr.log'
$p=Start-Process -FilePath $env:ComSpec -ArgumentList ('/d /c ""'+$buildFile+'""') -RedirectStandardOutput $buildOut -RedirectStandardError $buildErr -PassThru -Wait -NoNewWindow
if ($p.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $exe)) { throw "Native build failed. See $run" }
$argsList=@('--lists',"$Lists",'--rounds',"$Rounds",'--reps',"$Reps")
if ($DebugLayer) { $argsList+='--debug' }
# Do not stop another process automatically. Operator must reserve the idle GPU.
if (Get-Process -Name 'leila','leila-analysis','game_scarlett_master' -ErrorAction SilentlyContinue) { throw 'Leila/game is running; finish the current benchmark first.' }
$csv=Join-Path $run 'results.csv'
$err=Join-Path $run 'probe.stderr.log'
$p=Start-Process -FilePath $exe -ArgumentList $argsList -WorkingDirectory $run -RedirectStandardOutput $csv -RedirectStandardError $err -PassThru -NoNewWindow
if (-not $p.WaitForExit(900000)) { $p.Kill(); throw "Probe timed out; incomplete results in $run" }
$p.WaitForExit()
if ($p.ExitCode -ne 0) { throw "Native probe failed; see $err" }
$rows=@(Import-Csv -LiteralPath $csv)
if ($rows.Count -ne ($Reps*8) -or @($rows | Where-Object { $_.correct -ne '1' }).Count -ne 0) { throw 'Missing or non-parity measurements.' }
$receipt=[ordered]@{schema=1;source_sha256=(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash;exe_sha256=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash;results_sha256=(Get-FileHash -LiteralPath $csv -Algorithm SHA256).Hash;debug_layer=[bool]$DebugLayer;lists=$Lists;rounds=$Rounds;reps=$Reps;rows=$rows.Count;native_exit_code=$p.ExitCode;completed_utc=[DateTime]::UtcNow.ToString('o')}
$receipt | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $run 'receipt.json') -Encoding UTF8
Write-Host "Native scope probe completed: $run"
$rows | Group-Object test,execution,meter | ForEach-Object {
 $v=@($_.Group | ForEach-Object {[double]::Parse($_.fence_wall_us,[Globalization.CultureInfo]::InvariantCulture)} | Sort-Object)
 [pscustomobject]@{Arm=$_.Name;Samples=$v.Count;MedianWallUs=$v[[int][Math]::Floor($v.Count/2)]}
} | Format-Table -AutoSize

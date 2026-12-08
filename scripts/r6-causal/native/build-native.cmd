@echo off
setlocal
set "OUT=%~1"
if not defined OUT set "OUT=%TEMP%\leila-r6-causal-probe"
for %%I in ("%OUT%") do set "OUT=%%~fI"
if not exist "%OUT%" mkdir "%OUT%"
if not exist "%OUT%" exit /b 1
if /i "%VSCMD_ARG_TGT_ARCH%"=="x64" (
  where cl.exe >nul 2>&1 && goto build
)
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if not exist "%VSWHERE%" (
  echo Existing x64 MSVC environment or Visual Studio Build Tools required. 1>&2
  exit /b 1
)
set "VS="
for /f "usebackq delims=" %%I in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VS=%%I"
if not defined VS exit /b 1
call "%VS%\Common7\Tools\VsDevCmd.bat" -arch=x64 -host_arch=x64
if errorlevel 1 exit /b 1
:build
pushd "%OUT%"
if errorlevel 1 exit /b 1
cl.exe /nologo /std:c++20 /EHsc /O2 /W4 /DUNICODE /D_UNICODE "%~dp0submit_probe.cpp" /Fe:submit_probe.exe /Fo:submit_probe.obj /link d3d12.lib dxgi.lib d3dcompiler.lib
set "RC=%ERRORLEVEL%"
popd
exit /b %RC%

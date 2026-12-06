@echo off
setlocal
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0Collect-Leila-Stall.ps1" %*
echo.
pause
endlocal

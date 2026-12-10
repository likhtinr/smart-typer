@echo off
setlocal
call "%~dp0tools\windows\run.cmd" Start
set "result=%errorlevel%"
if not "%result%"=="0" echo Failed with exit code %result%.
if not defined SHUST_NO_PAUSE pause
exit /b %result%

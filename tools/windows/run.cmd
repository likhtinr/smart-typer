@echo off
setlocal EnableExtensions DisableDelayedExpansion
cd /d "%~dp0..\.." || exit /b 1
call :env
if errorlevel 1 exit /b 1
if /i "%~1"=="test" goto test
if /i "%~1"=="build" goto build
if /i "%~1"=="start" goto start
if /i "%~1"=="check" goto check
echo Usage: run.cmd start / test / build / check
exit /b 2

:env
set "SDK=D:\DevTools\WindowsSDK"
set "WORK=D:\DevTools\SmartTyper"
set "KIT=%SDK%\microsoft.windows.sdk.cpp\c"
set "LIBKIT=%SDK%\microsoft.windows.sdk.cpp.x64\c"
set "VER=10.0.26100.0"
set "TEMP=%WORK%\temp"
set "TMP=%TEMP%"
set "TMPDIR=%TEMP%"
set "CARGO_HOME=%WORK%\cargo"
set "CARGO_TARGET_DIR=%WORK%\target"
set "npm_config_cache=%WORK%\npm-cache"
for %%D in ("%TEMP%" "%CARGO_HOME%" "%CARGO_TARGET_DIR%" "%npm_config_cache%") do if not exist "%%~D\." mkdir "%%~D" || exit /b 1
set "VS=D:\VS C++"
if not exist "%VS%\Common7\Tools\VsDevCmd.bat" for /f "usebackq delims=" %%V in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VS=%%V"
for %%F in ("%VS%\Common7\Tools\VsDevCmd.bat" "%KIT%\bin\%VER%\x64\rc.exe" "%KIT%\Include\%VER%\um\Windows.h" "%LIBKIT%\um\x64\kernel32.lib" "%LIBKIT%\ucrt\x64\ucrt.lib" "node_modules\.bin\tauri.cmd") do if not exist "%%~F" (
 echo Missing: %%~F
 exit /b 1
)
set "VSCMD_START_DIR=%CD%"
call "%VS%\Common7\Tools\VsDevCmd.bat" -no_logo -arch=x64 -host_arch=x64
if errorlevel 1 exit /b 1
cd /d "%~dp0..\.." || exit /b 1
set "PATH=%VCToolsInstallDir%bin\Hostx64\x64;%KIT%\bin\%VER%\x64;%PATH%"
set "LIB=%LIBKIT%\um\x64;%LIBKIT%\ucrt\x64;%LIB%"
set "INCLUDE=%KIT%\Include\%VER%\um;%KIT%\Include\%VER%\ucrt;%KIT%\Include\%VER%\shared;%KIT%\Include\%VER%\winrt;%INCLUDE%"
set "WEBVIEW2_USER_DATA_FOLDER=%WORK%\webview-dev"
set "RC=%KIT%\bin\%VER%\x64\rc.exe"
set "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=%VCToolsInstallDir%bin\Hostx64\x64\link.exe"
if not exist "%CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER%" exit /b 1
if not defined CARGO_BUILD_JOBS set "CARGO_BUILD_JOBS=6"
exit /b 0

:check
echo TEMP=%TEMP%
echo CARGO_HOME=%CARGO_HOME%
echo CARGO_TARGET_DIR=%CARGO_TARGET_DIR%
echo LINKER=%CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER%
where rc.exe
where link.exe
call npm.cmd config get cache
cargo -V
node -v
call node_modules\.bin\tauri.cmd -V
exit /b %errorlevel%

:test
node tools/signing/verify.cjs
if errorlevel 1 exit /b 1
call npm.cmd run build
if errorlevel 1 exit /b 1
node "%~dp0storage.test.cjs"
if errorlevel 1 exit /b 1
cargo test --locked --manifest-path src-tauri\Cargo.toml
exit /b %errorlevel%

:build
call node_modules\.bin\tauri.cmd build --ci --bundles nsis --config "%~dp0local-build.json"
if errorlevel 1 exit /b 1
echo Local installer: %CARGO_TARGET_DIR%\release\bundle\nsis
exit /b 0

:start
tasklist /FI "IMAGENAME eq smart-typer.exe" /NH | findstr /I /L /C:"smart-typer.exe" >nul
if not errorlevel 1 (
 echo Shustropis is already running. Exit it from the tray before starting development mode.
 exit /b 2
)
echo Using a separate development profile. Exit from the tray when done.
node "%~dp0dev.cjs"
exit /b %errorlevel%



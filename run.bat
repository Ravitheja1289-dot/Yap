@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"

echo ========================================================
echo                     Yap Launcher
echo   Ultra-Low Latency Ambient Voice Dictation for Windows
echo ========================================================
echo.

if "%1"=="--dev" goto dev_mode
if "%1"=="--menu" goto menu_mode
if "%1"=="--build" goto build_mode
if "%1"=="--test" goto test_mode
if "%1"=="--preview" goto preview_mode

:: Direct launch by default if standalone executable exists
if exist "Yap.exe" (
    echo [RUN] Launching Yap ambient voice dictation...
    start "" "%~dp0Yap.exe"
    exit /b 0
)

if exist "target\release\yap-app.exe" (
    echo [RUN] Launching yap-app.exe...
    start "" "%~dp0target\release\yap-app.exe"
    exit /b 0
)

:menu_mode
if exist "%USERPROFILE%\.cargo\bin" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

where node >nul 2>nul
if %errorlevel% neq 0 (
    echo [ERROR] Standalone Yap.exe was not found, and Node.js is not in PATH.
    echo Install Node.js 18+ from https://nodejs.org or run:
    echo   winget install OpenJS.NodeJS.LTS
    pause
    exit /b 1
)

where cargo >nul 2>nul
if %errorlevel% neq 0 (
    echo [ERROR] Rust / Cargo is not found in PATH.
    echo Install Rust from https://rustup.rs or run:
    echo   winget install Rustlang.Rustup
    pause
    exit /b 1
)

set "HAS_MSVC=0"
where link.exe >nul 2>nul && set "HAS_MSVC=1"
if "%HAS_MSVC%"=="0" if exist "%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" (
    for /f "usebackq delims=" %%i in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2^>nul`) do set "HAS_MSVC=1"
)
if "%HAS_MSVC%"=="0" (
    echo [WARNING] Visual Studio C++ Build Tools ^(link.exe^) were not detected.
    echo Desktop builds require the Desktop development with C++ workload:
    echo   winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
    echo ^(Option 3: Web Preview still works without C++ Build Tools.^)
    echo.
)

if not exist "ui\node_modules" (
    echo [SETUP] Installing UI dependencies...
    cd ui && call npm install && cd ..
)

echo Select an option:
echo   1. Launch Standalone Desktop App (auto-builds if needed)
echo   2. Launch Live Dev Mode (Vite + Tauri dev with hot reloading)
echo   3. Launch Web Preview (Vite UI Dev in Browser)
echo   4. Build Standalone Release Executable (Yap.exe)
echo   5. Run Workspace Test Suite (Cargo tests + UI build + STT tests)
echo   6. Exit
echo.

set /p choice="Enter choice [1-6]: "

if "%choice%"=="1" goto launch_mode
if "%choice%"=="2" goto dev_mode
if "%choice%"=="3" goto preview_mode
if "%choice%"=="4" goto build_mode
if "%choice%"=="5" goto test_mode
if "%choice%"=="6" exit /b 0

echo Invalid choice.
exit /b 1

:launch_mode
if exist "Yap.exe" (
    echo [RUN] Launching Standalone Yap Application...
    start "" "%~dp0Yap.exe"
    exit /b 0
)
if exist "target\release\yap-app.exe" (
    echo [RUN] Launching yap-app.exe...
    start "" "%~dp0target\release\yap-app.exe"
    exit /b 0
)
goto dev_mode

:dev_mode
if exist "%USERPROFILE%\.cargo\bin" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
echo [RUN] Starting Yap Desktop in Live Dev Mode...
call npx --prefix ui tauri dev
exit /b %errorlevel%

:preview_mode
echo [RUN] Starting Vite Browser Preview...
cd ui && call npm run dev
exit /b %errorlevel%

:build_mode
if exist "%USERPROFILE%\.cargo\bin" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
echo [BUILD] Building UI, standalone Yap.exe, and Windows installers...
call npm --prefix ui run build
if %errorlevel% neq 0 (
    echo [ERROR] UI build failed!
    pause
    exit /b %errorlevel%
)
call npx --prefix ui tauri build
if %errorlevel% neq 0 (
    echo [ERROR] Tauri build failed!
    pause
    exit /b %errorlevel%
)
if exist "target\release\yap-app.exe" (
    copy /Y target\release\yap-app.exe Yap.exe
    echo.
    echo [SUCCESS] Build complete!
    echo   - Portable executable : Yap.exe
    echo   - Windows installers  : target\release\bundle\ ^(NSIS .exe ^& .msi^)
) else (
    echo [ERROR] Build artifact target\release\yap-app.exe not found!
)
pause
exit /b 0

:test_mode
echo [TEST] Running workspace test suite...
echo --- 1/3 Running Rust cargo test --workspace ---
call cargo test --workspace
if %errorlevel% neq 0 (
    echo [ERROR] Cargo tests failed!
    pause
    exit /b %errorlevel%
)
echo --- 2/3 Building UI assets (tsc + vite) ---
call npm --prefix ui run build
if %errorlevel% neq 0 (
    echo [ERROR] UI build failed!
    pause
    exit /b %errorlevel%
)
echo --- 3/3 Running voice pipeline integration test ---
call npx --prefix ui tsx src/state/test_voice_pipeline.ts
if %errorlevel% neq 0 (
    echo [ERROR] Voice pipeline integration test failed!
    pause
    exit /b %errorlevel%
)
echo.
echo ========================================================
echo [PASS] All tests passed! Repository is 100% verified.
echo ========================================================
pause
exit /b 0

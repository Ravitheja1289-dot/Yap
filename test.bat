@echo off
setlocal enabledelayedexpansion

echo ========================================================
echo             Yap Test Suite Runner
echo ========================================================
echo.

if not defined CMAKE_GENERATOR set "CMAKE_GENERATOR=Visual Studio 17 2022"
if not defined LIBCLANG_PATH (
    for /d %%D in ("%LOCALAPPDATA%\Programs\Python\Python*") do (
        if exist "%%D\Lib\site-packages\clang\native\libclang.dll" (
            set "_LC=%%D\Lib\site-packages\clang\native"
            set "LIBCLANG_PATH=!_LC:\=/!"
        )
    )
)
if not defined BINDGEN_EXTRA_CLANG_ARGS (
    for /f "delims=" %%F in ('powershell -NoProfile -Command "$fso=New-Object -ComObject Scripting.FileSystemObject; $inc=@(); $m=Get-ChildItem 'C:\Program Files*\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\include' -EA 0 | Sort FullName -Desc | Select -First 1; if($m){$inc+='-I'+($fso.GetFolder($m.FullName).ShortPath -replace '\\','/')}; $s=Get-ChildItem 'C:\Program Files*\Windows Kits\10\Include\*' -EA 0 | ?{Test-Path (Join-Path $_.FullName 'ucrt')} | Sort Name -Desc | Select -First 1; if($s){'ucrt','shared','um'|%{ $p=Join-Path $s.FullName $_; if(Test-Path $p){$inc+='-I'+($fso.GetFolder($p).ShortPath -replace '\\','/')}}}; $inc -join ' '"') do (
        set "BINDGEN_EXTRA_CLANG_ARGS=%%F"
    )
)

echo [1/3] Running Rust workspace tests (model_manager, desktop commands, yap-core)...
call cargo test --workspace
if %errorlevel% neq 0 (
    echo.
    echo [FAILURE] Rust workspace tests failed!
    exit /b %errorlevel%
)

echo.
echo [2/3] Checking UI compilation and types (tsc + vite build)...
cd ui
call npm run build
if %errorlevel% neq 0 (
    echo.
    echo [FAILURE] UI build check failed!
    cd ..
    exit /b %errorlevel%
)
cd ..

echo.
echo [3/3] Running Voice Recognition Pipeline Integration Test...
call npm --prefix ui test
if %errorlevel% neq 0 (
    echo.
    echo [FAILURE] Voice recognition pipeline test failed!
    exit /b %errorlevel%
)

echo.
echo ========================================================
echo [SUCCESS] All Rust tests passed, UI built, and Voice Pipeline verified!
echo ========================================================

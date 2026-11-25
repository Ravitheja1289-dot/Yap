@echo off
setlocal

echo ========================================================
echo             Yap Test Suite Runner
echo ========================================================
echo.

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
call npx --prefix ui tsx ui/src/state/test_voice_pipeline.ts
if %errorlevel% neq 0 (
    echo.
    echo [FAILURE] Voice recognition pipeline test failed!
    exit /b %errorlevel%
)

echo.
echo ========================================================
echo [SUCCESS] All Rust tests passed, UI built, and Voice Pipeline verified!
echo ========================================================

<#
.SYNOPSIS
    Yap 1-Click Launch and Development Script for Windows.
.DESCRIPTION
    Checks prerequisites, manages frontend dependencies, and boots the Yap
    desktop application, browser preview, or test suites.
.PARAMETER Mode
    Execution mode: 'desktop', 'browser', 'test', 'build'. Defaults to interactive prompt.
#>

[CmdletBinding()]
param(
    [ValidateSet('desktop', 'browser', 'test', 'build', 'interactive')]
    [string]$Mode = 'interactive'
)

$ErrorActionPreference = 'Stop'

function Write-YapHeader {
    Write-Host ""
    Write-Host "========================================================" -ForegroundColor Cyan
    Write-Host "                  Yap Windows Launcher                  " -ForegroundColor Cyan
    Write-Host "========================================================" -ForegroundColor Cyan
    Write-Host ""
}

function Add-CargoToSessionPath {
    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if ((Test-Path $cargoBin) -and ($env:PATH -notlike "*$cargoBin*")) {
        $env:PATH = "$cargoBin;$env:PATH"
    }
}

function Test-MsvcBuildTools {
    if (Get-Command link.exe -ErrorAction SilentlyContinue) {
        return $true
    }
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
        if (-not [string]::IsNullOrWhiteSpace($installPath)) {
            return $true
        }
    }
    return $false
}

function Install-MissingWingetPackage {
    param(
        [string]$DisplayName,
        [string]$PackageId,
        [string]$OverrideArgs = ""
    )

    if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
        Write-Host "    [!] winget not available. Please install $DisplayName manually." -ForegroundColor Red
        return $false
    }

    $answer = Read-Host "    Install $DisplayName now via winget? (Y/n)"
    if ($answer -eq 'n' -or $answer -eq 'N') {
        return $false
    }

    Write-Host "    [*] Installing $DisplayName ($PackageId)..." -ForegroundColor Yellow
    if ([string]::IsNullOrWhiteSpace($OverrideArgs)) {
        winget install --id $PackageId -e --accept-package-agreements --accept-source-agreements
    } else {
        winget install --id $PackageId -e --accept-package-agreements --accept-source-agreements --override $OverrideArgs
    }

    return ($LASTEXITCODE -eq 0)
}

function Test-Prerequisites {
    param(
        [bool]$RequireNativeToolchain = $true
    )

    Write-Host "[*] Checking environment prerequisites..." -ForegroundColor Gray
    Add-CargoToSessionPath

    if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
        Write-Host "    [MISSING] Node.js 18+ was not found in PATH." -ForegroundColor Red
        $installed = Install-MissingWingetPackage -DisplayName "Node.js LTS" -PackageId "OpenJS.NodeJS.LTS"
        if (-not $installed) {
            Write-Error "Node.js is required. Install from https://nodejs.org and re-run."
            exit 1
        }
    }

    if ($RequireNativeToolchain) {
        if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            Write-Host "    [MISSING] Rust / Cargo was not found in PATH." -ForegroundColor Red
            $installed = Install-MissingWingetPackage -DisplayName "Rust (rustup)" -PackageId "Rustlang.Rustup"
            Add-CargoToSessionPath
            if (-not $installed -or -not (Get-Command cargo -ErrorAction SilentlyContinue)) {
                Write-Error "Rust / Cargo is required. Install from https://rustup.rs and open a new terminal."
                exit 1
            }
        }

        if (-not (Test-MsvcBuildTools)) {
            Write-Host "    [MISSING] Visual Studio C++ Build Tools (link.exe) not found." -ForegroundColor Red
            Write-Host "              Rust on Windows (MSVC) requires the Desktop development with C++ workload." -ForegroundColor Gray
            $installed = Install-MissingWingetPackage `
                -DisplayName "Visual Studio 2022 Build Tools (C++)" `
                -PackageId "Microsoft.VisualStudio.2022.BuildTools" `
                -OverrideArgs "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
            if (-not $installed -or -not (Test-MsvcBuildTools)) {
                Write-Error "Visual Studio C++ Build Tools are required for desktop builds. You can still run browser preview: .\run.ps1 -Mode browser"
                exit 1
            }
        }
    }

    $nodeVersion = (node -v).Trim()
    Write-Host "    [OK] Node.js : $nodeVersion" -ForegroundColor Green
    if ($RequireNativeToolchain) {
        $cargoVersion = (cargo --version).Trim()
        Write-Host "    [OK] Rust    : $cargoVersion" -ForegroundColor Green
        Write-Host "    [OK] MSVC    : Visual Studio C++ Build Tools detected" -ForegroundColor Green
    }

    if (-not (Test-Path "ui\node_modules")) {
        Write-Host "[*] Installing UI dependencies (node_modules not found)..." -ForegroundColor Yellow
        Push-Location "ui"
        try {
            npm install
        } finally {
            Pop-Location
        }
        Write-Host "    [OK] UI packages installed." -ForegroundColor Green
    }
}

function Initialize-WhisperBindgenEnv {
    if (-not $env:CMAKE_GENERATOR) {
        $env:CMAKE_GENERATOR = "Visual Studio 17 2022"
    }

    if (-not $env:LIBCLANG_PATH) {
        $clangCandidates = Get-ChildItem -Path "$env:LOCALAPPDATA\Programs\Python\Python*\Lib\site-packages\clang\native" -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending
        if ($clangCandidates) {
            $env:LIBCLANG_PATH = ($clangCandidates[0].FullName -replace '\\', '/')
        }
    }

    if (-not $env:BINDGEN_EXTRA_CLANG_ARGS) {
        $fso = New-Object -ComObject Scripting.FileSystemObject -ErrorAction SilentlyContinue
        $includes = @()

        $msvcRoot = Get-ChildItem -Path "C:\Program Files*\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\include" -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1
        if ($msvcRoot -and $fso) {
            $includes += "-I$($fso.GetFolder($msvcRoot.FullName).ShortPath -replace '\\', '/')"
        }

        $sdkRoot = Get-ChildItem -Path "C:\Program Files*\Windows Kits\10\Include\*" -ErrorAction SilentlyContinue |
            Where-Object { Test-Path (Join-Path $_.FullName "ucrt") } |
            Sort-Object Name -Descending | Select-Object -First 1
        if ($sdkRoot -and $fso) {
            foreach ($sub in @("ucrt", "shared", "um")) {
                $p = Join-Path $sdkRoot.FullName $sub
                if (Test-Path $p) {
                    $includes += "-I$($fso.GetFolder($p).ShortPath -replace '\\', '/')"
                }
            }
        }

        if ($includes.Count -gt 0) {
            $env:BINDGEN_EXTRA_CLANG_ARGS = ($includes -join " ")
        }
    }
}

function Invoke-AllTests {
    Initialize-WhisperBindgenEnv
    Write-Host "`n[*] Running Rust Workspace Tests..." -ForegroundColor Cyan
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Cargo tests failed!"
        exit $LASTEXITCODE
    }

    Write-Host "`n[*] Compiling UI frontend..." -ForegroundColor Cyan
    Push-Location "ui"
    try {
        npm run build
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Write-Host "`n[*] Running Voice Recognition Pipeline Integration Test..." -ForegroundColor Cyan
        npm test
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }

    Write-Host "`n[SUCCESS] All Rust tests and UI compilation checks passed successfully!" -ForegroundColor Green
}

function Invoke-DesktopBuild {
    Initialize-WhisperBindgenEnv
    Write-Host "`n[*] Building production Yap desktop executable and Windows installers..." -ForegroundColor Cyan
    node ui\node_modules\@tauri-apps\cli\tauri.js build
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Tauri build failed!"
        exit $LASTEXITCODE
    }
    if (Test-Path "target\release\yap-app.exe") {
        Copy-Item -Force "target\release\yap-app.exe" "Yap.exe"
        Write-Host "`n[SUCCESS] Build complete!" -ForegroundColor Green
        Write-Host "  - Portable executable : Yap.exe" -ForegroundColor Gray
        Write-Host "  - Windows installers  : target\release\bundle\ (NSIS .exe & .msi)" -ForegroundColor Gray
    }
}

function Start-DesktopDev {
    Initialize-WhisperBindgenEnv
    Write-Host "`n[*] Starting Yap Desktop Application (Tauri Dev)..." -ForegroundColor Cyan
    node ui\node_modules\@tauri-apps\cli\tauri.js dev
}

function Start-BrowserDev {
    Write-Host "`n[*] Starting Yap Studio & Widget Preview (Vite Dev)..." -ForegroundColor Cyan
    Push-Location "ui"
    try {
        npm run dev
    } finally {
        Pop-Location
    }
}
# Main Execution Flow
Write-YapHeader
$requireNative = ($Mode -ne 'browser')
Test-Prerequisites -RequireNativeToolchain $requireNative

if ($Mode -eq 'interactive') {
    Write-Host "`nPlease choose an action:" -ForegroundColor White
    Write-Host "  [1] Launch Desktop App (Tauri Dev Mode)" -ForegroundColor White
    Write-Host "  [2] Launch Browser Preview (Vite UI Dev)" -ForegroundColor White
    Write-Host "  [3] Run All Tests (Cargo workspace + UI build)" -ForegroundColor White
    Write-Host "  [4] Build Production Desktop App" -ForegroundColor White
    Write-Host "  [5] Exit" -ForegroundColor White
    Write-Host ""

    $choice = Read-Host "Enter option (1-5) [Default: 1]"
    if ([string]::IsNullOrWhiteSpace($choice)) { $choice = "1" }

    switch ($choice) {
        "1" { Start-DesktopDev }
        "2" { Start-BrowserDev }
        "3" { Invoke-AllTests }
        "4" { Invoke-DesktopBuild }
        "5" { Write-Host "Exiting launcher." -ForegroundColor Gray; exit 0 }
        default { Write-Host "Invalid option. Exiting." -ForegroundColor Red; exit 1 }
    }
} else {
    switch ($Mode) {
        'desktop' { Start-DesktopDev }
        'browser' { Start-BrowserDev }
        'test'    { Invoke-AllTests }
        'build'   { Invoke-DesktopBuild }
    }
}

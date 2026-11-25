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

function Test-Prerequisites {
    Write-Host "[*] Checking environment prerequisites..." -ForegroundColor Gray
    
    if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
        Write-Error "Node.js was not found in PATH. Please install Node.js 18+ from https://nodejs.org"
        exit 1
    }
    
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Error "Rust / Cargo was not found in PATH. Please install Rust from https://rustup.rs"
        exit 1
    }

    $nodeVersion = (node -v).Trim()
    $cargoVersion = (cargo --version).Trim()
    Write-Host "    [OK] Node.js : $nodeVersion" -ForegroundColor Green
    Write-Host "    [OK] Rust    : $cargoVersion" -ForegroundColor Green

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

function Start-DesktopDev {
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

function Invoke-AllTests {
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
    } finally {
        Pop-Location
    }

    Write-Host "`n[SUCCESS] All Rust tests and UI compilation checks passed successfully!" -ForegroundColor Green
}

function Invoke-DesktopBuild {
    Write-Host "`n[*] Building production Yap desktop bundle..." -ForegroundColor Cyan
    node ui\node_modules\@tauri-apps\cli\tauri.js build
}

# Main Execution Flow
Write-YapHeader
Test-Prerequisites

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

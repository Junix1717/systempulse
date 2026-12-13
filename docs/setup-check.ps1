<#
.SYNOPSIS
    Verifica que el entorno de desarrollo de SystemPulse cumple los requisitos minimos.

.DESCRIPTION
    Tarea 1.1 de la Fase 1. Solo lee informacion: no instala ni modifica nada.
    Sale con codigo 0 si todos los requisitos obligatorios se cumplen y 1 si falta alguno.

    Fuentes de los minimos (consultadas el 2026-12-12):
      - Tauri 2:    https://v2.tauri.app/start/prerequisites/
      - Angular 22: https://angular.dev/reference/versions

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File docs\setup-check.ps1
#>

$ErrorActionPreference = 'Stop'
$results = New-Object System.Collections.Generic.List[object]

function Add-Result {
    param(
        [string]$Name,
        [ValidateSet('OK', 'FALTA', 'AVISO', 'INFO')][string]$Status,
        [string]$Found,
        [string]$Required,
        [string]$Hint = ''
    )
    $results.Add([pscustomobject]@{
        Herramienta = $Name
        Estado      = $Status
        Encontrado  = $Found
        Requerido   = $Required
        Nota        = $Hint
    })
}

# Ejecuta un comando nativo y devuelve su salida como texto, o $null si no existe o falla.
function Get-CommandOutput {
    param([string]$Command, [string[]]$Arguments)
    if (-not (Get-Command $Command -ErrorAction SilentlyContinue)) { return $null }
    # En Windows PowerShell 5.1, con 'Stop', cualquier linea que un programa nativo escriba
    # en stderr (rustup lo hace con mensajes informativos) se convierte en excepcion.
    # Se relaja solo dentro de esta funcion y se juzga el resultado por $LASTEXITCODE.
    $ErrorActionPreference = 'Continue'
    try {
        $out = & $Command @Arguments 2>$null
        if ($LASTEXITCODE -ne 0) { return $null }
        return ($out | Out-String).Trim()
    } catch {
        return $null
    }
}

# Extrae la primera version x.y.z de un texto.
function Get-Version {
    param([string]$Text)
    if ($Text -match '(\d+)\.(\d+)\.(\d+)') {
        return [version]"$($Matches[1]).$($Matches[2]).$($Matches[3])"
    }
    return $null
}

# --- Rust (rustup + toolchain MSVC) -------------------------------------------------
# Minimo 1.92: lo exige Tauri 2.13 (y cubre la edicion 2024, disponible desde 1.85).
# Debe coincidir con `rust-version` en el Cargo.toml raiz.
$rustMin = [version]'1.92.0'
$rustupOut = Get-CommandOutput 'rustup' @('--version')
if ($null -eq $rustupOut) {
    $hint = 'winget install --id Rustlang.Rustup'
    if (Test-Path "$env:USERPROFILE\.cargo\bin\rustup.exe") {
        $hint = 'Instalado pero fuera del PATH: reinicia la terminal'
    }
    Add-Result 'rustup' 'FALTA' '-' 'instalado' $hint
} else {
    Add-Result 'rustup' 'OK' (Get-Version $rustupOut) 'instalado'

    $hostTriple = Get-CommandOutput 'rustup' @('show', 'active-toolchain')
    if ($hostTriple -match 'msvc') {
        Add-Result 'Toolchain Rust' 'OK' ($hostTriple -split '\s')[0] 'stable-*-msvc'
    } else {
        Add-Result 'Toolchain Rust' 'FALTA' "$hostTriple" 'stable-*-msvc' 'rustup default stable-msvc'
    }
}

$rustcVer = Get-Version (Get-CommandOutput 'rustc' @('--version'))
if ($null -eq $rustcVer) {
    Add-Result 'rustc' 'FALTA' '-' ">= $rustMin" 'Se instala con rustup'
} elseif ($rustcVer -lt $rustMin) {
    Add-Result 'rustc' 'FALTA' $rustcVer ">= $rustMin" 'rustup update stable'
} else {
    Add-Result 'rustc' 'OK' $rustcVer ">= $rustMin"
}

$cargoVer = Get-Version (Get-CommandOutput 'cargo' @('--version'))
if ($null -eq $cargoVer) {
    Add-Result 'cargo' 'FALTA' '-' 'instalado' 'Se instala con rustup'
} else {
    Add-Result 'cargo' 'OK' $cargoVer 'instalado'
}

# --- Microsoft C++ Build Tools ("Desktop development with C++") ---------------------
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vcFound = $null
if (Test-Path $vswhere) {
    $vcFound = & $vswhere -products * -latest `
        -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
        -property displayName 2>$null
}
if ([string]::IsNullOrWhiteSpace($vcFound)) {
    Add-Result 'C++ Build Tools (MSVC)' 'FALTA' '-' 'Desktop development with C++' `
        'Visual Studio Build Tools con la carga de trabajo de C++'
} else {
    Add-Result 'C++ Build Tools (MSVC)' 'OK' $vcFound 'Desktop development with C++'
}

# --- Windows SDK (incluido por defecto en la carga de trabajo de C++) ---------------
# El enlazador MSVC necesita las bibliotecas del SDK (kernel32.lib, etc.).
$sdkLib = "${env:ProgramFiles(x86)}\Windows Kits\10\Lib"
$sdkVersions = @()
if (Test-Path $sdkLib) {
    $sdkVersions = Get-ChildItem $sdkLib -Directory | Where-Object { $_.Name -match '^10\.' } |
        Sort-Object { [version]$_.Name } | Select-Object -ExpandProperty Name
}
if ($sdkVersions.Count -eq 0) {
    Add-Result 'Windows SDK' 'FALTA' '-' 'Windows 10/11 SDK' 'Se instala con la carga de trabajo de C++'
} else {
    Add-Result 'Windows SDK' 'OK' ($sdkVersions | Select-Object -Last 1) 'Windows 10/11 SDK'
}

# --- WebView2 Runtime ---------------------------------------------------------------
$wv2Keys = @(
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
    'HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
    'HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
)
$wv2 = $null
foreach ($key in $wv2Keys) {
    if (Test-Path $key) {
        $pv = (Get-ItemProperty $key -ErrorAction SilentlyContinue).pv
        if ($pv -and $pv -ne '0.0.0.0') { $wv2 = $pv; break }
    }
}
if ($null -eq $wv2) {
    Add-Result 'WebView2 Runtime' 'FALTA' '-' 'instalado' 'Evergreen Bootstrapper de Microsoft'
} else {
    Add-Result 'WebView2 Runtime' 'OK' $wv2 'instalado'
}

# --- Node.js (Angular 22: ^22.22.3 || ^24.15.0 || ^26.0.0) --------------------------
$nodeRanges = @(
    @{ Major = 22; Min = [version]'22.22.3' },
    @{ Major = 24; Min = [version]'24.15.0' },
    @{ Major = 26; Min = [version]'26.0.0' }
)
$nodeReq = '^22.22.3 | ^24.15.0 | ^26.0.0'
$nodeVer = Get-Version (Get-CommandOutput 'node' @('--version'))
if ($null -eq $nodeVer) {
    Add-Result 'Node.js' 'FALTA' '-' $nodeReq 'Instala una version LTS'
} else {
    $range = $nodeRanges | Where-Object { $_.Major -eq $nodeVer.Major }
    if ($range -and $nodeVer -ge $range.Min) {
        Add-Result 'Node.js' 'OK' $nodeVer $nodeReq
    } else {
        Add-Result 'Node.js' 'FALTA' $nodeVer $nodeReq 'Version no soportada por Angular 22'
    }
}

$npmVer = Get-Version (Get-CommandOutput 'npm' @('--version'))
if ($null -eq $npmVer) {
    Add-Result 'npm' 'FALTA' '-' 'instalado' 'Viene con Node.js'
} else {
    Add-Result 'npm' 'OK' $npmVer 'instalado'
}

# --- Angular CLI (informativo: el proyecto usara su copia local) --------------------
$ngOut = Get-CommandOutput 'ng' @('version')
$ngVer = $null
if ($ngOut -match 'Angular CLI\s*:\s*(\d+\.\d+\.\d+)') { $ngVer = [version]$Matches[1] }
if ($null -eq $ngVer) {
    Add-Result 'Angular CLI (global)' 'INFO' '-' '22.x' 'Opcional: el proyecto fija su propia version'
} elseif ($ngVer.Major -ne 22) {
    Add-Result 'Angular CLI (global)' 'AVISO' $ngVer '22.x' 'Se usara la version local del proyecto'
} else {
    Add-Result 'Angular CLI (global)' 'OK' $ngVer '22.x'
}

# --- Tauri CLI (dependencia de desarrollo de npm: @tauri-apps/cli) -----------------
# Se usa con `npm run tauri ...`. Solo existe tras `npm install` en la raiz del repo.
$repoRoot = Split-Path -Parent $PSScriptRoot
$tauriBin = Join-Path $repoRoot 'node_modules\.bin\tauri.cmd'
$tauriVer = $null
if (Test-Path $tauriBin) { $tauriVer = Get-Version (Get-CommandOutput $tauriBin @('--version')) }
if ($null -eq $tauriVer) {
    Add-Result 'Tauri CLI (npm)' 'AVISO' '-' '2.x' 'Ejecuta npm install en la raiz del repo'
} elseif ($tauriVer.Major -ne 2) {
    Add-Result 'Tauri CLI (npm)' 'FALTA' $tauriVer '2.x' 'Version distinta de 2.x'
} else {
    Add-Result 'Tauri CLI (npm)' 'OK' $tauriVer '2.x'
}

# --- Git y GitHub CLI ---------------------------------------------------------------
$gitVer = Get-Version (Get-CommandOutput 'git' @('--version'))
if ($null -eq $gitVer) {
    Add-Result 'Git' 'FALTA' '-' 'instalado' 'winget install --id Git.Git'
} else {
    Add-Result 'Git' 'OK' $gitVer 'instalado'
}

$ghVer = Get-Version (Get-CommandOutput 'gh' @('--version'))
if ($null -eq $ghVer) {
    Add-Result 'GitHub CLI' 'INFO' '-' 'opcional' 'Util para crear el repo y revisar el CI'
} else {
    Add-Result 'GitHub CLI' 'OK' $ghVer 'opcional'
}

# --- Resumen ------------------------------------------------------------------------
$results | Format-Table -AutoSize -Wrap

$missing = @($results | Where-Object { $_.Estado -eq 'FALTA' })
if ($missing.Count -gt 0) {
    Write-Host "Faltan $($missing.Count) requisito(s) obligatorio(s)." -ForegroundColor Red
    exit 1
}
Write-Host 'Todos los requisitos obligatorios se cumplen.' -ForegroundColor Green
exit 0

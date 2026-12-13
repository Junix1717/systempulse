# Compara el recolector de memoria (examples/memory_probe.rs) con fuentes
# independientes de Windows, sin intervencion manual (tarea 2.4).
#
#   SystemPulse                      Referencia
#   total                            WMI Win32_ComputerSystem.TotalPhysicalMemory
#   available                        PDH \Memory\Available Bytes
#   commit / commit_limit            PDH \Memory\Committed Bytes / Commit Limit
#   pagefile_used / pagefile_total   WMI Win32_PageFileUsage (CurrentUsage / AllocatedBaseSize, MB)
#
# Ademas calcula "En uso" como lo muestra el Administrador de tareas
# (total - disponible - lista modificada) para medir la diferencia con used.
#
# Uso:
#   cargo build -p systempulse-core --example memory_probe
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\memory-compare.ps1 -Rounds 10
# Termina con codigo 1 si alguna comparacion supera su tolerancia.

param(
    [int]$Rounds = 10,
    [string]$Probe = "$PSScriptRoot\..\target\debug\examples\memory_probe.exe"
)

$ErrorActionPreference = 'Continue'
if (-not (Test-Path $Probe)) {
    Write-Host "No existe $Probe. Compila antes: cargo build -p systempulse-core --example memory_probe" -ForegroundColor Red
    exit 2
}

$MB = 1024 * 1024
# Tolerancias: los valores que cambian entre dos lecturas casi simultaneas
# (disponible, commit) tienen margen; los fijos deben coincidir.
$tolerance = [ordered]@{
    total          = 1 * $MB     # WMI redondea; en la practica coincide al byte
    available      = 256 * $MB
    commit         = 256 * $MB
    commit_limit   = 1 * $MB
    pagefile_used  = 64 * $MB
    pagefile_total = 1 * $MB     # WMI da MB enteros
}

$rows = @()
$failed = 0
$totalPhys = [uint64](Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
# Calentamiento: la primera llamada a Get-Counter y a CIM carga modulos y mueve
# ~150 MB entre la lectura del probe y la de referencia.
$null = Get-Counter '\Memory\Available Bytes'
$null = Get-CimInstance Win32_PageFileUsage
for ($i = 1; $i -le $Rounds; $i++) {
    $line = & $Probe 1 --raw
    $sp = @{}
    foreach ($pair in ($line -split ' ')) { $k, $v = $pair -split '='; $sp[$k] = $v }

    $c = (Get-Counter '\Memory\Available Bytes', '\Memory\Committed Bytes', '\Memory\Commit Limit', '\Memory\Modified Page List Bytes').CounterSamples
    $get = { param($name) [uint64](($c | Where-Object { $_.Path -like "*\$name" }).CookedValue) }
    $pf = @(Get-CimInstance Win32_PageFileUsage)
    $ref = [ordered]@{
        total          = $totalPhys
        available      = & $get 'available bytes'
        commit         = & $get 'committed bytes'
        commit_limit   = & $get 'commit limit'
        pagefile_used  = [uint64](($pf | Measure-Object CurrentUsage -Sum).Sum) * $MB
        pagefile_total = [uint64](($pf | Measure-Object AllocatedBaseSize -Sum).Sum) * $MB
    }
    $modified = & $get 'modified page list bytes'

    foreach ($k in $tolerance.Keys) {
        if ($sp[$k] -eq 'null') { $diff = $null; $ok = $false }
        else { $diff = [math]::Abs([double]$sp[$k] - [double]$ref[$k]); $ok = $diff -le $tolerance[$k] }
        if (-not $ok) { $failed++ }
        $rows += [pscustomobject]@{ ronda = $i; metrica = $k; systempulse_mb = [math]::Round([double]$sp[$k] / $MB); referencia_mb = [math]::Round([double]$ref[$k] / $MB); dif_mb = $(if ($null -ne $diff) { [math]::Round($diff / $MB, 1) } else { 'null' }); ok = $ok }
    }
    $inUseTm = [double]$sp['total'] - [double]$ref['available'] - $modified
    $rows += [pscustomobject]@{ ronda = $i; metrica = 'used vs En uso (sin modificada)'; systempulse_mb = [math]::Round([double]$sp['used'] / $MB); referencia_mb = [math]::Round($inUseTm / $MB); dif_mb = [math]::Round(([double]$sp['used'] - $inUseTm) / $MB, 1); ok = 'info' }
    Start-Sleep -Milliseconds 500
}

$rows | Where-Object { $_.ronda -eq 1 } | Format-Table -AutoSize | Out-String -Width 160 | Write-Host
Write-Host 'Resumen de todas las rondas (diferencia maxima, MB):'
$rows | Group-Object metrica | ForEach-Object {
    $d = $_.Group | Where-Object { $_.dif_mb -ne 'null' } | ForEach-Object { [math]::Abs([double]$_.dif_mb) }
    $bad = @($_.Group | Where-Object { $_.ok -eq $false }).Count
    '  {0,-32} max {1,8:N1}   fuera de tolerancia: {2}/{3}' -f $_.Name, ($d | Measure-Object -Maximum).Maximum, $bad, $_.Count | Write-Host
}
if ($failed -gt 0) { Write-Host "FALLO: $failed comparaciones fuera de tolerancia" -ForegroundColor Red; exit 1 }
Write-Host "OK: $Rounds rondas dentro de tolerancia" -ForegroundColor Green

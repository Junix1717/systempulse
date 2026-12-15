# Prueba de PDH con Windows en otro idioma (riesgo R9, cierre de la Fase 2).
#
# SystemPulse agrega sus contadores PDH con PdhAddEnglishCounterW, que acepta
# la ruta en ingles sea cual sea el idioma de Windows. Este script lo comprueba
# con el idioma de visualizacion cambiado (por ejemplo, a Espanol (Mexico)):
#
#   1. Muestra el idioma activo y si PDH usa nombres localizados: con Windows en
#      espanol, Get-Counter (que usa los nombres localizados) falla con la ruta
#      en ingles y funciona con la espanola.
#   2. cargo test -p systempulse-core (pruebas unitarias y de integracion).
#   3. cpu_probe 10 s: uso, frecuencia nominal y efectiva, sin "no disponible".
#   4. sampler_probe 15 s: el sampler real sin fallos ni plazos saltados.
#
# Uso (despues de cambiar el idioma y volver a iniciar sesion):
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\locale-check.ps1
# Termina con codigo 1 si falla algun paso. El paso 1 solo informa.

$ErrorActionPreference = 'Continue'
$root = Resolve-Path "$PSScriptRoot\.."
Set-Location $root
$failed = @()

Write-Host "== 1. Idioma" -ForegroundColor Cyan
Write-Host ("UI de Windows: {0}   formato regional: {1}" -f (Get-UICulture).Name, (Get-Culture).Name)
$override = Get-WinUILanguageOverride
Write-Host ("Idioma de visualizacion forzado: {0}" -f $(if ($override) { $override.Name } else { '(ninguno)' }))
$english = '\Processor(_Total)\% Processor Time'
$spanish = '\Procesador(_Total)\% de tiempo de procesador'
foreach ($path in @($english, $spanish)) {
    try {
        $v = (Get-Counter $path -ErrorAction Stop).CounterSamples[0].CookedValue
        Write-Host ("Get-Counter '{0}': OK ({1:N1})" -f $path, $v)
    } catch {
        Write-Host ("Get-Counter '{0}': falla" -f $path)
    }
}
Write-Host "Con Windows en espanol se espera: ingles falla, espanol OK (nombres localizados activos)."

Write-Host "`n== 2. cargo test -p systempulse-core" -ForegroundColor Cyan
$out = cargo test -p systempulse-core 2>&1 | ForEach-Object { "$_" }
$out | Select-String 'test result|panicked|FAILED' | ForEach-Object { $_.Line }
if ($LASTEXITCODE -ne 0) { $failed += 'cargo test' }

Write-Host "`n== 3. cpu_probe 10 s" -ForegroundColor Cyan
cargo build --release -q -p systempulse-core --example cpu_probe --example sampler_probe 2>&1 | Out-Null
$cpu = & "$root\target\release\examples\cpu_probe.exe" 10 2>&1 | ForEach-Object { "$_" }
$cpu | ForEach-Object { $_ }
$samples = @($cpu | Where-Object { $_ -match '^\s*\d+s\s+uso' })
$missing = @($samples | Where-Object { $_ -match 'no disponible|uso\s+--' })
$errors = @($cpu | Where-Object { $_ -match 'error' })
if ($samples.Count -lt 9 -or $missing.Count -gt 0 -or $errors.Count -gt 0) {
    $failed += "cpu_probe (muestras $($samples.Count), sin valor $($missing.Count), errores $($errors.Count))"
}

Write-Host "`n== 4. sampler_probe 15 s" -ForegroundColor Cyan
& "$root\target\release\examples\sampler_probe.exe" 15 2>&1 | ForEach-Object { "$_" }
if ($LASTEXITCODE -ne 0) { $failed += 'sampler_probe' }

Write-Host ""
if ($failed.Count -eq 0) {
    Write-Host "OK: PDH funciona con este idioma de Windows" -ForegroundColor Green
    exit 0
}
Write-Host ("FALLO: " + ($failed -join '; ')) -ForegroundColor Red
exit 1

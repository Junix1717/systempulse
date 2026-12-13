# Compara el recolector de discos (examples/disk_probe.rs) con fuentes
# independientes de Windows, sin intervencion manual (tarea 2.5).
#
#   SystemPulse                 Referencia
#   total / available           WMI Win32_LogicalDisk (Size / FreeSpace)
#   read_bps / write_bps        PDH \LogicalDisk(<id>)\Disk Read|Write Bytes/sec
#
# Durante la prueba escribe un archivo de -WriteMB MB en %TEMP% (con
# WriteThrough, para que llegue al disco) y lo borra al terminar. Compara los
# bytes escritos en toda la ventana segun cada fuente y comprueba que la
# escritura aparece en el volumen de %TEMP% (criterio de aceptacion de la 2.5).
#
# Uso:
#   cargo build -p systempulse-core --example disk_probe
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\disk-compare.ps1
# Termina con codigo 1 si alguna comparacion supera su tolerancia.

param(
    [int]$Seconds = 15,
    [int]$WriteMB = 1024,
    [string]$Probe = "$PSScriptRoot\..\target\debug\examples\disk_probe.exe"
)

$ErrorActionPreference = 'Continue'
if (-not (Test-Path $Probe)) {
    Write-Host "No existe $Probe. Compila antes: cargo build -p systempulse-core --example disk_probe" -ForegroundColor Red
    exit 2
}
$MB = 1024 * 1024
$failed = 0
function Test-Result($name, $ok, $detail) {
    $color = $(if ($ok) { 'Green' } else { 'Red' })
    Write-Host ('  {0,-48} {1}  {2}' -f $name, $(if ($ok) { 'OK   ' } else { 'FALLO' }), $detail) -ForegroundColor $color
    if (-not $ok) { $script:failed++ }
}

$tempVolume = (Split-Path -Qualifier $env:TEMP).ToUpper()
$probeOut = Join-Path $env:TEMP "systempulse-disk-probe-$PID.txt"
$testFile = Join-Path $env:TEMP "systempulse-disk-compare-$PID.bin"
$null = Get-Counter '\LogicalDisk(_Total)\Disk Write Bytes/sec'   # calentamiento

# 1. Probe en segundo plano, una muestra por segundo
$probeProc = Start-Process $Probe -PassThru -WindowStyle Hidden -RedirectStandardOutput $probeOut -ArgumentList $Seconds, '--raw'
Start-Sleep -Seconds 2
# 2. Escritura de prueba en un proceso aparte
$writer = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', "`$b = New-Object byte[] (8MB); (New-Object Random 1).NextBytes(`$b); `$fs = [IO.File]::Create('$testFile', 8MB, [IO.FileOptions]::WriteThrough); for (`$i = 0; `$i -lt $([math]::Ceiling($WriteMB / 8)); `$i++) { `$fs.Write(`$b, 0, `$b.Length) }; `$fs.Close()"
# 3. PDH en primer plano durante la misma ventana
$pdh = Get-Counter "\LogicalDisk($tempVolume)\Disk Write Bytes/sec", "\LogicalDisk($tempVolume)\Disk Read Bytes/sec" -SampleInterval 1 -MaxSamples ($Seconds - 2)
$probeProc.WaitForExit(15000) | Out-Null
foreach ($p in $probeProc, $writer) { if (-not $p.HasExited) { Stop-Process -Id $p.Id; Write-Host "detenido PID $($p.Id)" } }
Start-Sleep -Milliseconds 300
Remove-Item $testFile -ErrorAction SilentlyContinue

# Lecturas del probe
$rows = Get-Content $probeOut | ForEach-Object {
    $o = @{}; foreach ($pair in ($_ -split ' ')) { $k, $v = $pair -split '=', 2; $o[$k] = $v }; [pscustomobject]$o
}
Remove-Item $probeOut -ErrorAction SilentlyContinue
$vol = $rows | Where-Object { $_.id -eq $tempVolume }
Write-Host "Volumen de %TEMP%: $tempVolume ($(@($vol).Count) muestras del probe); volumenes listados: $(($rows.id | Sort-Object -Unique) -join ', ')"

# Totales de toda la ventana: no dependen de alinear los segundos de cada fuente
# (una escritura de 1 GB cae en uno o dos segundos y un desfase de 1 s la perderia).
$sum = { param($items, $field) ($items | Where-Object { $_.$field -ne 'null' } | ForEach-Object { [double]$_.$field } | Measure-Object -Sum).Sum }
$spWrite = [double](& $sum $vol 'write_bps'); $spRead = [double](& $sum $vol 'read_bps')
$refWrite = [double](($pdh | ForEach-Object { $_.CounterSamples[0].CookedValue } | Measure-Object -Sum).Sum)
$refRead = [double](($pdh | ForEach-Object { $_.CounterSamples[1].CookedValue } | Measure-Object -Sum).Sum)
$paired = @($vol | Where-Object { $_.write_bps -ne 'null' }).Count
Write-Host ("Escritura en la ventana: SystemPulse {0:N0} MB ({1} muestras), PDH {2:N0} MB ({3} muestras)" -f ($spWrite / $MB), $paired, ($refWrite / $MB), @($pdh).Count)
Write-Host ("Lectura en la ventana: SystemPulse {0:N0} MB, PDH {1:N0} MB" -f ($spRead / $MB), ($refRead / $MB))
Write-Host 'Resultados:'
Test-Result 'hay muestras con tasa' ($paired -ge 5) "$paired"
Test-Result "la escritura aparece en $tempVolume (>= 80 % de $WriteMB MB)" ($spWrite -ge 0.8 * $WriteMB * $MB) ('{0:N0} MB' -f ($spWrite / $MB))
$diff = [math]::Abs($spWrite - $refWrite) / [math]::Max($refWrite, 1)
Test-Result 'escritura total frente a PDH (tolerancia 10 %; el probe empieza 2 s antes)' ($diff -le 0.10) ('{0:P1}' -f $diff)
$others = $rows | Where-Object { $_.id -ne $tempVolume -and $_.write_bps -ne 'null' } | Measure-Object { [double]$_.write_bps } -Sum
Test-Result 'otros volumenes no reciben la escritura' ((-not $others.Count) -or $others.Sum -lt 0.1 * $WriteMB * $MB) $(if ($others.Count) { '{0:N0} MB' -f ($others.Sum / $MB) } else { 'sin otros volumenes' })

# Capacidad: lectura nueva despues de borrar el archivo, junto a la de WMI
$last = (& $Probe 1 --raw | ForEach-Object { $o = @{}; foreach ($pair in ($_ -split ' ')) { $k, $v = $pair -split '=', 2; $o[$k] = $v }; [pscustomobject]$o }) | Where-Object { $_.id -eq $tempVolume }
$wmi = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='$tempVolume'"
Test-Result 'capacidad frente a WMI (exacta)' ([uint64]$last.total -eq [uint64]$wmi.Size) "$($last.total) / $($wmi.Size)"
$freeDiff = [math]::Abs([double]$last.available - [double]$wmi.FreeSpace)
Test-Result 'libre frente a WMI (tolerancia 256 MB)' ($freeDiff -le 256 * $MB) ('{0:N1} MB' -f ($freeDiff / $MB))

Write-Host "Archivo de prueba borrado: $(-not (Test-Path $testFile))"
if ($failed -gt 0) { Write-Host "FALLO: $failed comprobaciones" -ForegroundColor Red; exit 1 }
Write-Host 'OK: todas las comprobaciones dentro de tolerancia' -ForegroundColor Green

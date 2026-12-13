# Compara el recolector de red (examples/network_probe.rs) con PDH, sin
# intervencion manual (tarea 2.6).
#
#   SystemPulse                  Referencia
#   interfaces listadas          Get-NetAdapter -IncludeHidden: HardwareInterface y Status = Up
#   rx_bps / tx_bps (totales)    PDH \Network Interface(<adaptador>)\Bytes Received|Sent/sec
#   rx_total / tx_total          Get-NetAdapterStatistics (ReceivedBytes / SentBytes)
#
# Para generar trafico en los dos sentidos sin salir de la red local hace pings
# grandes al router de la ruta por defecto (cada uno, ~64 KB de ida y de vuelta),
# en varios procesos a la vez: el router limita el ICMP (~0,4 MB/s por sentido aqui).
# No descarga nada ni contacta con servicios externos.
#
# Uso:
#   cargo build -p systempulse-core --example network_probe
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\network-compare.ps1
# Termina con codigo 1 si alguna comparacion supera su tolerancia.

param(
    [int]$Seconds = 40,
    [int]$Parallel = 8,
    [int]$PingsEach = 25,
    [string]$Probe = "$PSScriptRoot\..\target\debug\examples\network_probe.exe"
)

$ErrorActionPreference = 'Continue'
if (-not (Test-Path $Probe)) {
    Write-Host "No existe $Probe. Compila antes: cargo build -p systempulse-core --example network_probe" -ForegroundColor Red
    exit 2
}
$MB = 1024 * 1024
$PingSize = 65000
$failed = 0
function Test-Result($name, $ok, $detail) {
    $color = $(if ($ok) { 'Green' } else { 'Red' })
    Write-Host ('  {0,-52} {1}  {2}' -f $name, $(if ($ok) { 'OK   ' } else { 'FALLO' }), $detail) -ForegroundColor $color
    if (-not $ok) { $script:failed++ }
}
function Read-Probe($lines) {
    $lines | ForEach-Object {
        $o = @{}; foreach ($pair in ($_ -split ' ')) { $k, $v = $pair -split '=', 2; $o[$k] = $v }; [pscustomobject]$o
    }
}

# Interfaz de la ruta por defecto: la que debe recibir el trafico
$route = Get-NetRoute -DestinationPrefix 0.0.0.0/0 -ErrorAction SilentlyContinue | Sort-Object RouteMetric | Select-Object -First 1
if (-not $route) { Write-Host 'Sin ruta por defecto: no hay red que medir.' -ForegroundColor Yellow; exit 2 }
$adapter = Get-NetAdapter -IncludeHidden | Where-Object { $_.ifIndex -eq $route.ifIndex }
$guid = $adapter.InterfaceGuid.Trim('{}').ToLower()
# PDH sustituye ( ) # / \ en los nombres de instancia
$pdhName = $adapter.InterfaceDescription.Replace('(', '[').Replace(')', ']').Replace('#', '_').Replace('/', '_').Replace('\', '_')
Write-Host "Interfaz activa: $($adapter.Name) ($($adapter.InterfaceDescription)), router $($route.NextHop)"

# 1. Interfaces listadas frente a las de hardware activas segun Windows
$snapshot = Read-Probe (& $Probe 1 --raw)
$expected = @(Get-NetAdapter -IncludeHidden | Where-Object { $_.HardwareInterface -and $_.Status -eq 'Up' } | ForEach-Object { $_.InterfaceGuid.Trim('{}').ToLower() }) | Sort-Object
$listed = @($snapshot | ForEach-Object { $_.id }) | Sort-Object
Test-Result 'interfaces = hardware y Up segun Get-NetAdapter' (($listed -join ',') -eq ($expected -join ',')) "$($listed.Count) listadas, $($expected.Count) esperadas"
$all = @(Get-NetAdapter -IncludeHidden).Count
Write-Host "  (Windows tiene $all adaptadores; se descartan $($all - $listed.Count) virtuales o inactivos)"

# 2. Totales frente a Get-NetAdapterStatistics
$stats = Get-NetAdapterStatistics -Name $adapter.Name
$mine = $snapshot | Where-Object { $_.id -eq $guid }
$rxDiff = [math]::Abs([double]$mine.rx_total - [double]$stats.ReceivedBytes)
$txDiff = [math]::Abs([double]$mine.tx_total - [double]$stats.SentBytes)
Test-Result 'total recibido frente a Get-NetAdapterStatistics (1 MB)' ($rxDiff -le $MB) ('{0:N1} KB' -f ($rxDiff / 1KB))
Test-Result 'total enviado frente a Get-NetAdapterStatistics (1 MB)' ($txDiff -le $MB) ('{0:N1} KB' -f ($txDiff / 1KB))

# 3. Trafico de prueba: probe en segundo plano, pings al router y PDH en la misma ventana
$probeOut = Join-Path $env:TEMP "systempulse-net-probe-$PID.txt"
$null = Get-Counter "\Network Interface($pdhName)\Bytes Received/sec"   # calentamiento
$probeProc = Start-Process $Probe -PassThru -WindowStyle Hidden -RedirectStandardOutput $probeOut -ArgumentList $Seconds, '--raw'
Start-Sleep -Seconds 2
$pingOut = 1..$Parallel | ForEach-Object { Join-Path $env:TEMP "systempulse-net-ping-$PID-$_.txt" }
$pingers = $pingOut | ForEach-Object { Start-Process ping -PassThru -WindowStyle Hidden -RedirectStandardOutput $_ -ArgumentList '-n', $PingsEach, '-l', $PingSize, '-w', '1000', $route.NextHop }
$pdh = Get-Counter "\Network Interface($pdhName)\Bytes Received/sec", "\Network Interface($pdhName)\Bytes Sent/sec" -SampleInterval 1 -MaxSamples ($Seconds - 4)
$probeProc.WaitForExit(15000) | Out-Null
foreach ($p in @($probeProc) + $pingers) { if (-not $p.HasExited) { Stop-Process -Id $p.Id; Write-Host "  detenido PID $($p.Id)" } }
$replies = ($pingOut | ForEach-Object { (Select-String $_ -Pattern 'Reply from|Respuesta desde' | Measure-Object).Count } | Measure-Object -Sum).Sum
$pingOut | ForEach-Object { Remove-Item $_ -ErrorAction SilentlyContinue }
$rows = Read-Probe (Get-Content $probeOut) | Where-Object { $_.id -eq $guid }
Remove-Item $probeOut -ErrorAction SilentlyContinue

# Misma ventana en las dos fuentes: muestras del probe cuyo intervalo (el segundo
# anterior a su hora) cae dentro de la ventana de PDH.
$pdhFirst = ([DateTimeOffset]$pdh[0].Timestamp).ToUnixTimeMilliseconds() - 1000
$pdhLast = ([DateTimeOffset]$pdh[-1].Timestamp).ToUnixTimeMilliseconds()
$inWindow = $rows | Where-Object { [int64]$_.ts -gt $pdhFirst + 500 -and [int64]$_.ts -le $pdhLast + 500 }
$sum = { param($items, $field) [double](($items | Where-Object { $_.$field -ne 'null' } | ForEach-Object { [double]$_.$field } | Measure-Object -Sum).Sum) }
$spRx = & $sum $inWindow 'rx_bps'; $spTx = & $sum $inWindow 'tx_bps'
$refRx = [double](($pdh | ForEach-Object { $_.CounterSamples[0].CookedValue } | Measure-Object -Sum).Sum)
$refTx = [double](($pdh | ForEach-Object { $_.CounterSamples[1].CookedValue } | Measure-Object -Sum).Sum)
$pingBytes = [double]$replies * $PingSize
Write-Host ("Ventana ({0} s PDH, {1} muestras del probe): recibido SystemPulse {2:N1} MB / PDH {3:N1} MB; enviado SystemPulse {4:N1} MB / PDH {5:N1} MB" -f @($pdh).Count, @($inWindow).Count, ($spRx / $MB), ($refRx / $MB), ($spTx / $MB), ($refTx / $MB))
Write-Host ("Pings con respuesta: {0} de {1} (~{2:N1} MB por sentido)" -f $replies, ($Parallel * $PingsEach), ($pingBytes / $MB))
Test-Result 'hay pings con respuesta' ($replies -gt 0) "$replies"
Test-Result 'la recepcion aparece en la interfaz activa (>= 80 % de las respuestas)' ($spRx -ge 0.8 * $pingBytes) ('{0:N1} MB' -f ($spRx / $MB))
Test-Result 'el envio aparece en la interfaz activa (>= 80 % de las respuestas)' ($spTx -ge 0.8 * $pingBytes) ('{0:N1} MB' -f ($spTx / $MB))
$rxErr = [math]::Abs($spRx - $refRx) / [math]::Max($refRx, 1); $txErr = [math]::Abs($spTx - $refTx) / [math]::Max($refTx, 1)
Test-Result 'recibido en la ventana frente a PDH (10 %)' ($rxErr -le 0.10) ('{0:P1}' -f $rxErr)
Test-Result 'enviado en la ventana frente a PDH (10 %)' ($txErr -le 0.10) ('{0:P1}' -f $txErr)
if ($failed -gt 0) { Write-Host "FALLO: $failed comprobaciones" -ForegroundColor Red; exit 1 }
Write-Host 'OK: todas las comprobaciones dentro de tolerancia' -ForegroundColor Green

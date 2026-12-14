# Compara el recolector de procesos (examples/process_probe.rs) con Windows, sin
# intervencion manual (tarea 2.7).
#
#   SystemPulse                     Referencia
#   numero de procesos              Get-Process (sin el PID 0)
#   memoria (privada) por proceso   PDH \Process V2(<nombre>:<pid>)\Working Set - Private
#   CPU de un proceso con carga     PDH \Process V2(...)\% Processor Time / procesadores logicos
#   suma del CPU de los procesos    CPU total de PDH (lo mide el propio probe en la misma ventana)
#   detalle (ruta, usuario)         solo se informa: sin elevacion falta en los servicios
#
# La carga es un PowerShell ocupando un hilo durante ~25 s: se detiene por PID.
#
# Uso:
#   cargo build -p systempulse-core --example process_probe
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\process-compare.ps1
# Termina con codigo 1 si alguna comparacion supera su tolerancia.

param(
    [int]$Seconds = 8,
    [string]$Probe = "$PSScriptRoot\..\target\debug\examples\process_probe.exe"
)

$ErrorActionPreference = 'Continue'
if (-not (Test-Path $Probe)) {
    Write-Host "No existe $Probe. Compila antes: cargo build -p systempulse-core --example process_probe" -ForegroundColor Red
    exit 2
}
$MB = 1024 * 1024
$failed = 0
function Test-Result($name, $ok, $detail) {
    $color = $(if ($ok) { 'Green' } else { 'Red' })
    Write-Host ('  {0,-58} {1}  {2}' -f $name, $(if ($ok) { 'OK   ' } else { 'FALLO' }), $detail) -ForegroundColor $color
    if (-not $ok) { $script:failed++ }
}
function Read-Probe($lines) {
    $lines | ForEach-Object {
        $o = @{}
        $kind = $(if ($_.StartsWith('sample ')) { 'sample' } else { 'process' })
        $text = $_ -replace '^sample ', ''
        $head, $name = $text -split ' name=', 2
        foreach ($pair in ($head -split ' ')) { $k, $v = $pair -split '=', 2; $o[$k] = $v }
        $o['name'] = $name; $o['kind'] = $kind
        [pscustomobject]$o
    }
}
$logical = (Get-CimInstance Win32_ComputerSystem).NumberOfLogicalProcessors

# Carga: un hilo ocupado en un proceso aparte
$load = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', '$e=(Get-Date).AddSeconds(25); while((Get-Date) -lt $e){}'
Start-Sleep -Seconds 2
$loadInstance = "\Process V2(powershell:$($load.Id))\% Processor Time"

# Probe y PDH en la misma ventana
$probeOut = Join-Path $env:TEMP "systempulse-proc-probe-$PID.txt"
$probeProc = Start-Process $Probe -PassThru -WindowStyle Hidden -RedirectStandardOutput $probeOut -ArgumentList $Seconds, '--raw'
$pdhLoad = Get-Counter $loadInstance -SampleInterval 1 -MaxSamples ($Seconds - 1) -ErrorAction SilentlyContinue
$probeProc.WaitForExit(30000) | Out-Null
$all = Read-Probe (Get-Content $probeOut)
Remove-Item $probeOut -ErrorAction SilentlyContinue

$listed = @(Get-Process | Where-Object { $_.Id -ne 0 }).Count
if (-not $load.HasExited) { Stop-Process -Id $load.Id; Write-Host "  carga detenida (PID $($load.Id))" }

$samples = @($all | Where-Object { $_.kind -eq 'sample' })
$procs = @($all | Where-Object { $_.kind -eq 'process' })
Write-Host ("Probe: {0} muestras; {1} procesos en la ultima, leidos en {2} ms de media" -f $samples.Count, $procs.Count, [math]::Round((($samples | ForEach-Object { [double]$_.ms }) | Measure-Object -Average).Average, 1))

# 1. Numero de procesos
Test-Result 'procesos frente a Get-Process (+-10, cambian entre lecturas)' ([math]::Abs($procs.Count - $listed) -le 10) "$($procs.Count) / $listed"

# 2. Suma del CPU frente al total (criterio de aceptacion: +-10 puntos)
$valid = @($samples | Where-Object { $_.total -ne 'null' } | Select-Object -Skip 1)
$diffs = @($valid | ForEach-Object { [double]$_.total - [double]$_.sum })
$maxDiff = ($diffs | ForEach-Object { [math]::Abs($_) } | Measure-Object -Maximum).Maximum
$meanDiff = ($diffs | Measure-Object -Average).Average
Test-Result 'suma del CPU de los procesos frente al total (10 puntos)' ($valid.Count -gt 0 -and $maxDiff -le 10) ('max {0:N1}, media total-suma {1:N1} puntos en {2} muestras' -f $maxDiff, $meanDiff, $valid.Count)

# 3. CPU del proceso con carga frente a PDH
$mine = $procs | Where-Object { [int]$_.pid -eq $load.Id }
$refLoad = (($pdhLoad | ForEach-Object { $_.CounterSamples[0].CookedValue } | Measure-Object -Average).Average) / $logical
$expected = 100 / $logical
if ($mine -and $mine.cpu -ne 'null') {
    $cpu = [double]$mine.cpu
    Test-Result 'CPU del proceso con carga frente a PDH Process V2 (1,5 puntos)' ([math]::Abs($cpu - $refLoad) -le 1.5) ('{0:N2} % / PDH {1:N2} % (un hilo = {2:N2} %)' -f $cpu, $refLoad, $expected)
} else {
    Test-Result 'CPU del proceso con carga frente a PDH Process V2 (1,5 puntos)' $false 'el proceso de carga no aparece'
}

# 4. Memoria privada de los 15 procesos con mas memoria frente a PDH. La memoria
# de los navegadores cambia en segundos: se lee el probe y justo despues PDH, en
# 3 rondas, y cuenta la menor diferencia de cada proceso. Se descartan las
# muestras de PDH no validas (Status distinto de 0).
$best = @{}
foreach ($round in 1..3) {
    $snap = Read-Probe (& $Probe 1 --raw) | Where-Object { $_.kind -eq 'process' }
    $pdhMem = (Get-Counter '\Process V2(*)\Working Set - Private' -ErrorAction SilentlyContinue).CounterSamples | Where-Object { $_.Status -eq 0 }
    $byInstance = @{}
    foreach ($s in $pdhMem) { $byInstance[$s.InstanceName] = $s.CookedValue }
    $top = $snap | Sort-Object { [double]$_.mem } -Descending | Select-Object -First 15
    foreach ($p in $top) {
        $key = "$([IO.Path]::GetFileNameWithoutExtension($p.name).ToLower()):$($p.pid)"
        if (-not $byInstance.ContainsKey($key)) { continue }
        $ref = $byInstance[$key]
        $diff = [math]::Abs([double]$p.mem - $ref)
        if (-not $best.ContainsKey($key) -or $diff -lt $best[$key].diff) {
            $best[$key] = @{ diff = $diff; tol = [math]::Max(4 * $MB, 0.05 * $ref); text = ('{0} ({1:N1} / {2:N1} MB)' -f $p.name, ([double]$p.mem / $MB), ($ref / $MB)) }
        }
    }
}
$bad = @($best.Values | Where-Object { $_.diff -gt $_.tol } | ForEach-Object { $_.text })
$worst = ($best.Values | ForEach-Object { $_.diff } | Measure-Object -Maximum).Maximum
Test-Result 'memoria privada de los mayores frente a PDH (5 % o 4 MB)' ($best.Count -ge 10 -and $bad.Count -eq 0) ('{0} comparados, peor diferencia {1:N1} MB {2}' -f $best.Count, ($worst / $MB), ($bad -join '; '))
# 5. Detalle: sin panico y con los campos que Windows permite (informativo)
$detail = & $Probe --detail
$detailOk = $LASTEXITCODE -eq 0
Test-Result 'detalle de todos los procesos sin errores' $detailOk ($detail | Select-Object -First 2 | Out-String).Trim().Replace("`r`n", ' | ')

if ($failed -gt 0) { Write-Host "FALLO: $failed comprobaciones" -ForegroundColor Red; exit 1 }
Write-Host 'OK: todas las comprobaciones dentro de tolerancia' -ForegroundColor Green

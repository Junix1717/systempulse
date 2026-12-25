<#
.SYNOPSIS
  Prueba de estabilidad: deja la app abierta horas y busca fugas lentas.

.DESCRIPTION
  Arranca la app (build de release), abre una vista (Procesos por defecto, la
  mas exigente: recibe ~300 procesos por segundo) y cada minuto anota del
  backend y de sus procesos WebView2:

  - working set y private bytes;
  - handles y hilos;
  - CPU del ultimo minuto (normalizada entre los procesadores logicos);
  - cuanto de la ventana esta a la vista y si el equipo sigue enchufado.

  Al terminar ignora los primeros -SkipMinutes (calentamiento), calcula la
  tendencia de cada serie (pendiente por minimos cuadrados, por hora) y compara
  la mediana de los primeros 30 minutos validos con la de los ultimos 30.
  Una fuga es una subida sostenida, no un pico: por eso se mira la tendencia.

  Criterios (fijados antes de medir, ver docs/TESTING.md):
  - backend: private bytes crece menos de 2 MB/h, handles menos de 20/h e
    hilos menos de 1/h (el thread pool de Windows crea y destruye hilos solo:
    lo que importa es que no suban de forma sostenida);
  - WebView2: private bytes crece menos de 10 MB/h.

  La ventana se queda encima de las demas (sin quitar el foco) para que
  WebView2 siga pintando: tapada o minimizada, el consumo no es el real (y
  minimizada, la app pausa el envio). Si baja del 80 % visible en mas del 5 %
  de las muestras, el resultado no vale (codigo 4). Exige el portatil
  enchufado (salvo -AllowBattery).

  Guarda una fila por minuto en el CSV de -Csv. Cierra la app de forma
  ordenada al final; solo fuerza el cierre del proceso que lanzo el script.

  El archivo usa solo ASCII para que Windows PowerShell 5.1 lo lea bien.

.EXAMPLE
  npm run tauri build -- --no-bundle
  powershell -ExecutionPolicy Bypass -File scripts\measure-stability.ps1 -Minutes 180 -Csv stability.csv
#>
param(
    [string]$Exe = 'target\release\systempulse.exe',
    [int]$Minutes = 180,
    [int]$SkipMinutes = 10,
    [int]$SampleSeconds = 60,
    [string]$View = 'processes',
    [string]$Csv = 'stability.csv',
    [switch]$AllowBattery
)

$ErrorActionPreference = 'Continue'
$logicalCpus = [Environment]::ProcessorCount

Add-Type -Namespace SystemPulse -Name Win32Stability -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
[StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT point);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
[DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr hWnd, uint flags);
'@
$W = [SystemPulse.Win32Stability]

function Get-VisiblePct([IntPtr]$window) {
    if ($window -eq [IntPtr]::Zero -or $W::IsIconic($window)) { return 0 }
    $rect = New-Object SystemPulse.Win32Stability+RECT
    [void]$W::GetWindowRect($window, [ref]$rect)
    $hits = 0
    foreach ($i in 1..5) {
        foreach ($j in 1..5) {
            $point = New-Object SystemPulse.Win32Stability+POINT
            $point.X = $rect.Left + [int](($rect.Right - $rect.Left) * $i / 6)
            $point.Y = $rect.Top + [int](($rect.Bottom - $rect.Top) * $j / 6)
            $top = $W::GetAncestor($W::WindowFromPoint($point), 2)
            if ($top -eq $window) { $hits++ }
        }
    }
    return 100 * $hits / 25
}

function Get-Median([double[]]$values) {
    $sorted = @($values | Sort-Object)
    $n = $sorted.Count
    if ($n -eq 0) { return [double]::NaN }
    if ($n % 2 -eq 1) { return $sorted[[int][math]::Floor($n / 2)] }
    return ($sorted[$n / 2 - 1] + $sorted[$n / 2]) / 2
}

# Pendiente por minimos cuadrados de y frente a x (x en horas).
function Get-Slope([double[]]$x, [double[]]$y) {
    $n = $x.Count
    if ($n -lt 2) { return [double]::NaN }
    $mx = ($x | Measure-Object -Average).Average
    $my = ($y | Measure-Object -Average).Average
    $num = 0.0; $den = 0.0
    for ($i = 0; $i -lt $n; $i++) {
        $num += ($x[$i] - $mx) * ($y[$i] - $my)
        $den += ($x[$i] - $mx) * ($x[$i] - $mx)
    }
    if ($den -eq 0) { return 0 }
    return $num / $den
}

# El backend y sus msedgewebview2.exe descendientes (se rehace en cada muestra:
# WebView2 puede crear o cerrar procesos).
function Get-AppTree([int]$rootId) {
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name)
    $ids = New-Object 'System.Collections.Generic.HashSet[int]'
    [void]$ids.Add($rootId)
    do {
        $added = $false
        foreach ($p in $all) {
            if ($ids.Contains([int]$p.ParentProcessId) -and -not $ids.Contains([int]$p.ProcessId)) {
                [void]$ids.Add([int]$p.ProcessId)
                $added = $true
            }
        }
    } while ($added)
    $webview = @($all | Where-Object { $ids.Contains([int]$_.ProcessId) -and $_.Name -eq 'msedgewebview2.exe' } |
        ForEach-Object { [int]$_.ProcessId })
    return $webview
}

function Test-OnAc {
    $battery = @(Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue)
    return ($battery.Count -eq 0) -or ($battery[0].BatteryStatus -eq 2)
}

if (-not (Test-Path $Exe)) { Write-Output "No existe $Exe (npm run tauri build -- --no-bundle)."; exit 2 }
if (@(Get-Process -Name systempulse -ErrorAction SilentlyContinue).Count -gt 0) {
    Write-Output 'Hay una instancia de systempulse abierta: cierrala antes de medir.'
    exit 2
}
if (-not $AllowBattery -and -not (Test-OnAc)) { Write-Output 'El portatil no esta enchufado.'; exit 3 }
$scheme = (powercfg /getactivescheme) -join ' '

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9335'
$app = Start-Process -FilePath $Exe -PassThru
Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
if ($View) {
    & node "$PSScriptRoot\open-view.mjs" 9335 $View | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Write-Output "No se pudo abrir la vista '$View'."
        [void]$app.CloseMainWindow()
        if (-not $app.WaitForExit(10000)) { Stop-Process -Id $app.Id -Force }
        exit 5
    }
}
Start-Sleep -Seconds 5
$app.Refresh()
$window = $app.MainWindowHandle
# HWND_TOPMOST; SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
[void]$W::SetWindowPos($window, [IntPtr](-1), 0, 0, 0, 0, 0x13)

Write-Output "Midiendo $Minutes min (PID $($app.Id), vista '$View'). Plan: $scheme"
"minute,backendWsMB,backendPrivMB,backendHandles,backendThreads,backendCpuPct,webviewProcs,webviewWsMB,webviewPrivMB,webviewHandles,webviewCpuPct,visiblePct,onAc" |
    Out-File -FilePath $Csv -Encoding ascii

$clock = [Diagnostics.Stopwatch]::StartNew()
$lastCpu = @{}
$lastMs = 0.0
$rows = New-Object System.Collections.ArrayList
$died = $false
$next = $SampleSeconds
$total = $Minutes * 60
while ($next -le $total) {
    $wait = $next - $clock.Elapsed.TotalSeconds
    if ($wait -gt 0) { Start-Sleep -Milliseconds ([int]($wait * 1000)) }
    $backend = Get-Process -Id $app.Id -ErrorAction SilentlyContinue
    if ($null -eq $backend) { $died = $true; break }
    $nowMs = $clock.Elapsed.TotalMilliseconds
    $elapsed = $nowMs - $lastMs
    $cpu = @{}
    $cpu[$app.Id] = $backend.TotalProcessorTime.TotalMilliseconds
    $wv = @{ procs = 0; ws = 0L; priv = 0L; handles = 0; cpuMs = 0.0 }
    foreach ($procId in (Get-AppTree $app.Id)) {
        $p = Get-Process -Id $procId -ErrorAction SilentlyContinue
        if ($null -eq $p) { continue }
        $cpu[$procId] = $p.TotalProcessorTime.TotalMilliseconds
        $wv.procs++
        $wv.ws += $p.WorkingSet64
        $wv.priv += $p.PrivateMemorySize64
        $wv.handles += $p.HandleCount
        if ($lastCpu.ContainsKey($procId)) { $wv.cpuMs += $cpu[$procId] - $lastCpu[$procId] }
    }
    $backendCpuMs = if ($lastCpu.ContainsKey($app.Id)) { $cpu[$app.Id] - $lastCpu[$app.Id] } else { 0 }
    $toPct = { param($ms) [math]::Round(100.0 * $ms / $elapsed / $logicalCpus, 3) }
    $row = [pscustomobject]@{
        minute         = [math]::Round($nowMs / 60000, 2)
        backendWsMB    = [math]::Round($backend.WorkingSet64 / 1MB, 2)
        backendPrivMB  = [math]::Round($backend.PrivateMemorySize64 / 1MB, 2)
        backendHandles = $backend.HandleCount
        backendThreads = $backend.Threads.Count
        backendCpuPct  = (& $toPct $backendCpuMs)
        webviewProcs   = $wv.procs
        webviewWsMB    = [math]::Round($wv.ws / 1MB, 2)
        webviewPrivMB  = [math]::Round($wv.priv / 1MB, 2)
        webviewHandles = $wv.handles
        webviewCpuPct  = (& $toPct $wv.cpuMs)
        visiblePct     = (Get-VisiblePct $window)
        onAc           = (Test-OnAc)
    }
    [void]$rows.Add($row)
    (@($row.PSObject.Properties | ForEach-Object { $_.Value }) -join ',') | Out-File -FilePath $Csv -Append -Encoding ascii
    $lastCpu = $cpu
    $lastMs = $nowMs
    $next += $SampleSeconds
}

$closed = $false
if (-not $died) {
    [void]$app.CloseMainWindow()
    $closed = $app.WaitForExit(15000)
    if (-not $closed) { Stop-Process -Id $app.Id -Force }
}

# Analisis: sin el calentamiento ni la primera muestra de CPU.
$valid = @($rows | Where-Object { $_.minute -ge $SkipMinutes })
$hours = [double[]]@($valid | ForEach-Object { $_.minute / 60 })
$series = 'backendWsMB', 'backendPrivMB', 'backendHandles', 'backendThreads', 'webviewWsMB', 'webviewPrivMB', 'webviewHandles', 'webviewProcs', 'backendCpuPct', 'webviewCpuPct'
$window30 = [math]::Max(1, [int](30 * 60 / $SampleSeconds))
$summary = [ordered]@{}
foreach ($name in $series) {
    $values = [double[]]@($valid | ForEach-Object { $_.$name })
    $first = if ($values.Count) { Get-Median $values[0..([math]::Min($window30, $values.Count) - 1)] } else { [double]::NaN }
    $last = if ($values.Count) { Get-Median $values[([math]::Max(0, $values.Count - $window30))..($values.Count - 1)] } else { [double]::NaN }
    $summary[$name] = [ordered]@{
        slopePerHour = [math]::Round((Get-Slope $hours $values), 3)
        firstMedian  = [math]::Round($first, 2)
        lastMedian   = [math]::Round($last, 2)
        min          = ($values | Measure-Object -Minimum).Minimum
        max          = ($values | Measure-Object -Maximum).Maximum
    }
}
$lowVisible = @($rows | Where-Object { $_.visiblePct -lt 80 }).Count
$onBattery = @($rows | Where-Object { -not $_.onAc }).Count
$checks = [ordered]@{
    ranToTheEnd          = (-not $died) -and ($rows.Count -ge [int]($total / $SampleSeconds))
    closedInOrder        = $closed
    backendPrivUnder2MBh = $summary.backendPrivMB.slopePerHour -lt 2
    backendHandlesUnder20h = $summary.backendHandles.slopePerHour -lt 20
    backendThreadsUnder1h = $summary.backendThreads.slopePerHour -lt 1
    webviewPrivUnder10MBh = $summary.webviewPrivMB.slopePerHour -lt 10
}
$validRun = ($lowVisible -le [math]::Ceiling($rows.Count * 0.05)) -and ($AllowBattery -or $onBattery -eq 0)
$result = [ordered]@{
    minutes        = $Minutes
    samples        = $rows.Count
    analysedFrom   = $SkipMinutes
    plan           = $scheme
    lowVisible     = $lowVisible
    onBattery      = $onBattery
    validRun       = $validRun
    summary        = $summary
    checks         = $checks
    ok             = $validRun -and -not ($checks.Values -contains $false)
}
$result | ConvertTo-Json -Depth 4
if (-not $validRun) { exit 4 }
if ($result.ok) { exit 0 } else { exit 1 }

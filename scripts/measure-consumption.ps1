<#
.SYNOPSIS
  Mide el consumo de CPU y RAM de SystemPulse: backend y WebView2 por separado.

.DESCRIPTION
  Metodo definido en docs/adr/0005-objetivos-de-consumo.md (decision D5):

  - Arranca la app, espera un calentamiento y mide durante un tiempo fijo.
    Repite varias tandas y da la mediana de cada valor.
  - CPU %: tiempo de CPU consumido en la ventana de medicion / tiempo
    transcurrido / procesadores logicos (como el Administrador de tareas).
  - RAM: working set (RSS) y private bytes, promedio de muestras cada 5 s.
  - Backend = el proceso de la app. WebView2 = sus msedgewebview2.exe
    descendientes.
  - Ventana visible: en cada muestra comprueba cuanto de la ventana esta a la
    vista. Tapada o minimizada, WebView2 deja de pintar y el consumo sale mas
    bajo que el real: si baja del 80 % en alguna tanda, el script sale con 4.
    Con -KeepOnTop la ventana se queda encima de las demas mientras se mide, sin
    quitar el foco, para poder seguir usando el equipo.
  - Vista: por defecto se mide la vista general. Con -View cpu (o memory...)
    se abre esa vista antes del calentamiento, por CDP (scripts/open-view.mjs),
    con el puerto de depuracion abierto solo en esa tanda.
  - Condiciones: exige el portatil enchufado (salvo -AllowBattery) y anota
    el plan y el modo de energia, que deben ser siempre los mismos.

  La app se cierra de forma ordenada al final de cada tanda (como el boton de
  cerrar). Solo se cierra a la fuerza el proceso que lanzo el propio script.

  El archivo usa solo ASCII para que Windows PowerShell 5.1 lo lea bien.

.EXAMPLE
  npm run tauri build -- --no-bundle
  powershell -ExecutionPolicy Bypass -File scripts\measure-consumption.ps1
#>
param(
    [string]$Exe = 'target\release\systempulse.exe',
    [int]$WarmupSeconds = 30,
    [int]$MeasureSeconds = 120,
    [int]$Runs = 3,
    [switch]$AllowBattery,
    [switch]$KeepOnTop,
    [string]$View = ''
)

$ErrorActionPreference = 'Continue'
$logicalCpus = [Environment]::ProcessorCount
$memSampleSeconds = 5

Add-Type -Namespace SystemPulse -Name Win32 -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
[StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT point);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
[DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr hWnd, uint flags);
'@

# Porcentaje de la ventana a la vista: en una rejilla de 5 x 5 puntos, en cuantos
# la ventana que hay encima de todo es la de la app.
function Get-VisiblePct([IntPtr]$window) {
    if ($window -eq [IntPtr]::Zero -or [SystemPulse.Win32]::IsIconic($window)) { return 0 }
    $rect = New-Object SystemPulse.Win32+RECT
    [void][SystemPulse.Win32]::GetWindowRect($window, [ref]$rect)
    $hits = 0
    foreach ($i in 1..5) {
        foreach ($j in 1..5) {
            $point = New-Object SystemPulse.Win32+POINT
            $point.X = $rect.Left + [int](($rect.Right - $rect.Left) * $i / 6)
            $point.Y = $rect.Top + [int](($rect.Bottom - $rect.Top) * $j / 6)
            $top = [SystemPulse.Win32]::GetAncestor([SystemPulse.Win32]::WindowFromPoint($point), 2)
            if ($top -eq $window) { $hits++ }
        }
    }
    return 100 * $hits / 25
}

function Get-Median([double[]]$values) {
    $sorted = $values | Sort-Object
    $n = $sorted.Count
    if ($n -eq 0) { return [double]::NaN }
    if ($n % 2 -eq 1) { return $sorted[[int][math]::Floor($n / 2)] }
    return ($sorted[$n / 2 - 1] + $sorted[$n / 2]) / 2
}

# Conjunto de procesos de la app: el proceso raiz y todos sus descendientes.
function Get-AppProcessTree([int]$rootId) {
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
    $tree = @{}
    foreach ($p in $all) {
        if (-not $ids.Contains([int]$p.ProcessId)) { continue }
        $group = 'otros'
        if ([int]$p.ProcessId -eq $rootId) { $group = 'backend' }
        elseif ($p.Name -eq 'msedgewebview2.exe') { $group = 'webview' }
        $tree[[int]$p.ProcessId] = $group
    }
    return $tree
}

# Lectura de CPU acumulada (ms) y memoria (bytes) de cada proceso del arbol.
function Read-Counters([hashtable]$tree) {
    $result = @{}
    foreach ($procId in $tree.Keys) {
        $p = Get-Process -Id $procId -ErrorAction SilentlyContinue
        if ($null -eq $p) { continue }
        $result[$procId] = [pscustomobject]@{
            CpuMs   = $p.TotalProcessorTime.TotalMilliseconds
            Working = $p.WorkingSet64
            Private = $p.PrivateMemorySize64
        }
    }
    return $result
}

function Get-PowerConditions {
    $battery = @(Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue)
    # BatteryStatus 2 = conectado a la corriente. Sin bateria = equipo de sobremesa.
    $onAc = ($battery.Count -eq 0) -or ($battery[0].BatteryStatus -eq 2)
    $charge = if ($battery.Count -gt 0) { "$($battery[0].EstimatedChargeRemaining) %" } else { 'sin bateria' }
    $scheme = (powercfg /getactivescheme) -join ' '
    # Modo de energia de Windows 11 (Configuracion > Sistema > Energia).
    $overlay = $null
    try {
        $overlay = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes' -ErrorAction Stop).ActiveOverlayAcPowerScheme
    } catch { }
    $mode = switch ($overlay) {
        'ded574b5-45a0-4f42-8737-46345c09c238' { 'Mejor rendimiento' }
        '961cc777-2547-4f9d-8174-7d86181b8a7a' { 'Mejor eficiencia energetica' }
        { $_ -eq $null -or $_ -eq '' -or $_ -eq '00000000-0000-0000-0000-000000000000' } { 'Equilibrado' }
        default { "Desconocido ($overlay)" }
    }
    [pscustomobject]@{ OnAc = $onAc; Charge = $charge; Scheme = $scheme; Mode = $mode }
}

function Measure-Run([int]$index) {
    if ($View) { $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9334' }
    $app = Start-Process -FilePath $Exe -PassThru
    if ($View) {
        Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
        & node "$PSScriptRoot\open-view.mjs" 9334 $View | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Output "No se pudo abrir la vista '$View'."
            [void]$app.CloseMainWindow()
            if (-not $app.WaitForExit(10000)) { Stop-Process -Id $app.Id -Force }
            exit 5
        }
    }
    Start-Sleep -Seconds $WarmupSeconds

    $app.Refresh()
    $window = $app.MainWindowHandle
    if ($KeepOnTop) {
        # HWND_TOPMOST; SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
        [void][SystemPulse.Win32]::SetWindowPos($window, [IntPtr](-1), 0, 0, 0, 0, 0x13)
    }
    $tree = Get-AppProcessTree $app.Id
    $start = Read-Counters $tree
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $memSamples = New-Object System.Collections.ArrayList

    # Muestras de memoria con temporizacion por deadline (sin acumular retraso).
    $next = $memSampleSeconds
    while ($next -le $MeasureSeconds) {
        $wait = $next - $clock.Elapsed.TotalSeconds
        if ($wait -gt 0) { Start-Sleep -Milliseconds ([int]($wait * 1000)) }
        $now = Read-Counters $tree
        $sample = @{ backendWs = 0; backendPriv = 0; webviewWs = 0; webviewPriv = 0; visible = (Get-VisiblePct $window) }
        foreach ($procId in $now.Keys) {
            if ($tree[$procId] -eq 'backend') {
                $sample.backendWs += $now[$procId].Working; $sample.backendPriv += $now[$procId].Private
            } elseif ($tree[$procId] -eq 'webview') {
                $sample.webviewWs += $now[$procId].Working; $sample.webviewPriv += $now[$procId].Private
            }
        }
        [void]$memSamples.Add([pscustomobject]$sample)
        $next += $memSampleSeconds
    }

    $end = Read-Counters $tree
    $elapsedMs = $clock.Elapsed.TotalMilliseconds

    $cpuMs = @{ backend = 0.0; webview = 0.0; otros = 0.0 }
    foreach ($procId in $end.Keys) {
        $before = if ($start.ContainsKey($procId)) { $start[$procId].CpuMs } else { 0 }
        $cpuMs[$tree[$procId]] += $end[$procId].CpuMs - $before
    }
    $toPct = { param($ms) 100.0 * $ms / $elapsedMs / $logicalCpus }
    $mb = 1MB

    # Cierre ordenado; si no responde, se fuerza solo este proceso.
    [void]$app.CloseMainWindow()
    if (-not $app.WaitForExit(15000)) { Stop-Process -Id $app.Id -Force -Confirm:$false }

    [pscustomobject]@{
        Tanda              = $index
        VisiblePct         = [math]::Round(($memSamples | Measure-Object visible -Average).Average, 0)
        WebviewProcs       = @($tree.Values | Where-Object { $_ -eq 'webview' }).Count
        BackendCpuPct      = [math]::Round((& $toPct $cpuMs.backend), 3)
        WebviewCpuPct      = [math]::Round((& $toPct $cpuMs.webview), 3)
        TotalCpuPct        = [math]::Round((& $toPct ($cpuMs.backend + $cpuMs.webview + $cpuMs.otros)), 3)
        BackendWsMB        = [math]::Round(($memSamples | Measure-Object backendWs -Average).Average / $mb, 1)
        BackendPrivateMB   = [math]::Round(($memSamples | Measure-Object backendPriv -Average).Average / $mb, 1)
        WebviewWsMB        = [math]::Round(($memSamples | Measure-Object webviewWs -Average).Average / $mb, 1)
        WebviewPrivateMB   = [math]::Round(($memSamples | Measure-Object webviewPriv -Average).Average / $mb, 1)
    }
}

if (-not (Test-Path $Exe)) {
    Write-Output "No existe $Exe. Compila antes: npm run tauri build -- --no-bundle"
    exit 2
}
$power = Get-PowerConditions
if (-not $power.OnAc -and -not $AllowBattery) {
    Write-Output 'El portatil no esta enchufado: las mediciones no serian comparables (usa -AllowBattery para medir igualmente).'
    exit 3
}

Write-Output "Fecha:        $(Get-Date -Format 'yyyy-MM-dd HH:mm')"
Write-Output "Ejecutable:   $Exe ($([math]::Round((Get-Item $Exe).Length / 1MB, 1)) MB)"
Write-Output "Corriente:    $(if ($power.OnAc) { 'enchufado' } else { 'BATERIA' }) ($($power.Charge))"
Write-Output "Plan:         $($power.Scheme)"
Write-Output "Modo:         $($power.Mode)"
Write-Output "Vista:        $(if ($View) { $View } else { 'overview' })"
Write-Output "CPU logicas:  $logicalCpus"
Write-Output "Metodo:       $Runs tandas; calentamiento $WarmupSeconds s; medicion $MeasureSeconds s; memoria cada $memSampleSeconds s"
Write-Output ''

$results = @()
for ($i = 1; $i -le $Runs; $i++) {
    $results += Measure-Run $i
    if ($i -lt $Runs) { Start-Sleep -Seconds 5 }
}
$results | Format-Table -AutoSize | Out-String -Width 200 | Write-Output

$median = [ordered]@{ Tanda = 'mediana' }
foreach ($prop in ($results[0].PSObject.Properties.Name | Where-Object { $_ -ne 'Tanda' })) {
    $median[$prop] = Get-Median ([double[]]($results | ForEach-Object { $_.$prop }))
}
[pscustomobject]$median | Format-List | Out-String | Write-Output

if (@($results | Where-Object { $_.VisiblePct -lt 80 }).Count -gt 0) {
    Write-Output 'La ventana estuvo tapada o minimizada: la medicion no vale para el objetivo con la UI visible.'
    exit 4
}

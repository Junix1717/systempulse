# Registro por segundo de todos los contadores candidatos de CPU, para emparejar
# cada lectura del Administrador de tareas con la misma muestra (tarea 2.3).
# Todos los valores salen de la misma muestra de PDH.
#
# Columnas:
#   [ss/total s]  segundos transcurridos y duracion total
#   hora          HH:mm:ss de la muestra
#   uso_actual    % Processor Utility (_Total) recortado a 100  (formula descartada en la 2.3)
#   uso_media     media del % Processor Utility de cada nucleo, cada uno recortado a 100
#   uso_time      % Processor Time (_Total)  <- uso de SystemPulse (= Administrador de tareas)
#   vel_actual    % Processor Performance (_Total) x media de MaxMhz  <- effectiveFreqMhz (estimada)
#   vel_nominal   Processor Frequency (_Total)  <- nominalFreqMhz (= "Velocidad" del Adm. de tareas)
#
# Avisos: las lineas anteriores a -Warmup son la estabilizacion (no comparar);
# en cada segundo de -CaptureAt se muestra un aviso destacado y suena un pitido
# para tomar la captura (Administrador de tareas + esta ventana).
#
# Uso:
#   powershell -ExecutionPolicy Bypass -File scripts\cpu-compare.ps1 -Seconds 120 -OutFile <ruta.csv>
#   (en reposo: -Seconds 20 -Warmup 0 -CaptureAt 10,15)
#
# Solo ASCII: Windows PowerShell 5.1 lee mal los .ps1 UTF-8 sin BOM.

param(
    [int]$Seconds = 120,
    [int]$Warmup = 25,
    # Texto separado por comas: con -File, PowerShell pasa '10,15' como una sola cadena.
    [string]$CaptureAt = '30,45,60,75,90',
    [string]$OutFile
)

# Variable aparte: `` es [string] y PowerShell volveria a convertir la lista en texto.
$captureSeconds = @($CaptureAt -split '[,\s]+' | Where-Object { $_ -match '^\d+$' } | ForEach-Object { [int]$_ } |
    Where-Object { $_ -ge 1 -and $_ -le $Seconds } | Sort-Object -Unique)

function Invoke-Beep([int]$Frequency = 1000, [int]$Milliseconds = 250) {
    try { [console]::Beep($Frequency, $Milliseconds) } catch { [System.Media.SystemSounds]::Exclamation.Play() }
}

function Write-Banner([string]$Text, [ConsoleColor]$Back) {
    $line = ' ' * 74
    Write-Host $line -BackgroundColor $Back
    Write-Host ('  ' + $Text).PadRight(74) -ForegroundColor Black -BackgroundColor $Back
    Write-Host $line -BackgroundColor $Back
}

# Base por nucleo (MaxMhz) con CallNtPowerInformation, igual que el recolector.
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class SpPower {
  [StructLayout(LayoutKind.Sequential)] public struct PPI { public uint Number, MaxMhz, CurrentMhz, MhzLimit, MaxIdleState, CurrentIdleState; }
  [DllImport("powrprof.dll")] static extern uint CallNtPowerInformation(int level, IntPtr inBuf, uint inLen, [Out] PPI[] outBuf, uint outLen);
  public static uint[] MaxMhz(int n) {
    var a = new PPI[n];
    uint st = CallNtPowerInformation(11, IntPtr.Zero, 0, a, (uint)(Marshal.SizeOf(typeof(PPI)) * n));
    if (st != 0) throw new Exception("CallNtPowerInformation: " + st);
    var r = new uint[n]; for (int i = 0; i < n; i++) r[i] = a[i].MaxMhz; return r;
  }
}
'@
$logical = [Environment]::ProcessorCount
$meanBase = ([SpPower]::MaxMhz($logical) | Measure-Object -Average).Average
Write-Host ("Procesadores logicos: {0}; media de MaxMhz: {1:N1} MHz" -f $logical, $meanBase)
Write-Host ("Duracion: {0} s. Estabilizacion: primeros {1} s. Capturas en los segundos: {2}." -f $Seconds, $Warmup, ($captureSeconds -join ', '))
if ($Warmup -gt 0) {
    Write-Host ("Estabilizando la carga durante {0} s: todavia no tomes capturas..." -f $Warmup) -ForegroundColor Yellow
}

$paths = @(
    '\Processor Information(_Total)\% Processor Utility',
    '\Processor Information(_Total)\% Processor Time',
    '\Processor Information(_Total)\% Processor Performance',
    '\Processor Information(_Total)\Processor Frequency',
    '\Processor Information(*)\% Processor Utility'
)

$width = "$Seconds".Length
$script:n = 0
$rows = Get-Counter -Counter $paths -SampleInterval 1 -MaxSamples $Seconds | ForEach-Object {
    $script:n++
    $n = $script:n
    $s = $_.CounterSamples
    $total = { param($name) ($s | Where-Object { $_.InstanceName -eq '_total' -and $_.Path -like "*\$name" }).CookedValue }
    $cores = $s | Where-Object { $_.InstanceName -match '^\d+,\d+$' -and $_.Path -like '*% processor utility' }
    $capture = $captureSeconds -contains $n
    $row = [pscustomobject]@{
        segundo     = $n
        hora        = $_.Timestamp.ToString('HH:mm:ss')
        fase        = $(if ($n -le $Warmup) { 'estabilizacion' } else { 'medicion' })
        captura     = $(if ($capture) { 'si' } else { '' })
        uso_actual  = [math]::Round([math]::Min(100, (& $total '% processor utility')), 1)
        uso_media   = [math]::Round(($cores | ForEach-Object { [math]::Min(100, [math]::Max(0, $_.CookedValue)) } | Measure-Object -Average).Average, 1)
        uso_time    = [math]::Round((& $total '% processor time'), 1)
        vel_actual  = [math]::Round((& $total '% processor performance') / 100 * $meanBase)
        vel_nominal = [math]::Round((& $total 'processor frequency'))
    }

    $counter = '[{0}/{1} s]' -f "$n".PadLeft($width, '0'), $Seconds
    $text = '{0} {1}  uso_actual {2,5}  uso_media {3,5}  uso_time {4,5} | vel_actual {5,5}  vel_nominal {6,5}' -f $counter, $row.hora, $row.uso_actual, $row.uso_media, $row.uso_time, $row.vel_actual, $row.vel_nominal
    if ($capture) {
        Write-Banner ('>>> CAPTURA AHORA  {0}  (segundo {1}) <<<' -f $counter, $n) Yellow
        Write-Host $text -ForegroundColor Black -BackgroundColor Yellow
        Invoke-Beep 1200 300
    } elseif ($n -le $Warmup) {
        Write-Host "$text  (estabilizando)" -ForegroundColor DarkGray
    } else {
        Write-Host $text
    }
    if ($Warmup -gt 0 -and $n -eq $Warmup) {
        Write-Banner ('FIN DE LA ESTABILIZACION ({0} s): la carga ya es estable' -f $Warmup) Green
        Invoke-Beep 800 150
    }
    $row
}

if ($OutFile) {
    $rows | Export-Csv -Path $OutFile -NoTypeInformation -Encoding UTF8
}
Write-Banner ('PRUEBA TERMINADA: {0} muestras' -f $script:n) Cyan
if ($OutFile) { Write-Host "CSV: $OutFile" -ForegroundColor Cyan }
Invoke-Beep 900 200
Invoke-Beep 900 200

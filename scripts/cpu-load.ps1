# Carga de CPU estable para validar el recolector de CPU (tarea 2.3).
#
# Un solo proceso con N hilos en bucle (runspaces), en una ventana visible:
# los trabajos de `Start-Job` corren en procesos ocultos que Windows rebaja y
# la carga se caia a los ~28 s. El proceso termina solo al cumplirse -Seconds.
#
# Uso (abre una ventana nueva y devuelve su PID para poder cerrarla):
#   $p = Start-Process powershell -PassThru -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','scripts\cpu-load.ps1','-Threads','12','-Seconds','120'
#   Stop-Process -Id $p.Id      # solo si hay que pararla antes de tiempo
#
# Solo ASCII: Windows PowerShell 5.1 lee mal los .ps1 UTF-8 sin BOM.

param(
    [int]$Threads = 12,
    [int]$Seconds = 120
)

$Host.UI.RawUI.WindowTitle = "SystemPulse cpu-load: $Threads hilos, $Seconds s (PID $PID)"
$deadline = (Get-Date).AddSeconds($Seconds)
Write-Host "Carga de $Threads hilos hasta las $($deadline.ToString('HH:mm:ss')) (PID $PID)."

$pool = [runspacefactory]::CreateRunspacePool(1, $Threads)
$pool.Open()
$workers = foreach ($i in 1..$Threads) {
    $ps = [powershell]::Create()
    $ps.RunspacePool = $pool
    [void]$ps.AddScript({
        param($end)
        $x = 0
        while ([DateTime]::Now -lt $end) { $x++ }
    }).AddArgument($deadline)
    [pscustomobject]@{ PowerShell = $ps; Handle = $ps.BeginInvoke() }
}

foreach ($w in $workers) {
    [void]$w.PowerShell.EndInvoke($w.Handle)
    $w.PowerShell.Dispose()
}
$pool.Close()
Write-Host 'Carga terminada.'

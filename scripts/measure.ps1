<#
 Mide el consumo de un proceso en Windows frente al presupuesto de Atalaya.
 Uso:  .\scripts\measure.ps1 -Exe .\target\release\atalaya.exe -Seconds 300
 Definiciones (docs/ARQUITECTURA.md §1):
   CPU = % de UN núcleo (el Administrador de tareas divide por el nº de núcleos).
   RAM = suma de "Working Set - Private" de todos los procesos de la app.
 NOTA: script sin probar todavía en Windows 10; se verifica en la Fase 1 en ese equipo.
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [string[]]$AppArgs = @(),
    [int]$Seconds = 300,
    [double]$MaxCpu = 2.0,
    [double]$MaxRamMb = 80.0
)
$ErrorActionPreference = 'Stop'

$proc = if ($AppArgs.Count -gt 0) { Start-Process -FilePath $Exe -ArgumentList $AppArgs -PassThru } else { Start-Process -FilePath $Exe -PassThru }
try {
    Start-Sleep -Seconds 5   # el arranque no cuenta como reposo
    $ids = @{ $proc.Id = $true }
    $cores = [Environment]::ProcessorCount
    $first = $null; $ramMax = 0.0; $ramSum = 0.0; $n = 0
    $start = Get-Date
    while (((Get-Date) - $start).TotalSeconds -lt $Seconds) {
        # Incluye procesos hijos (p. ej. msedgewebview2 si se comparara con Tauri).
        Get-CimInstance Win32_Process | Where-Object { $ids.ContainsKey([int]$_.ParentProcessId) } |
            ForEach-Object { $ids[[int]$_.ProcessId] = $true }
        $procs = Get-Process -Id ($ids.Keys | ForEach-Object { $_ }) -ErrorAction SilentlyContinue
        if (-not $procs) { Write-Warning 'El proceso terminó antes de completar la ventana'; break }
        $cpuSec = ($procs | Measure-Object -Property TotalProcessorTime.TotalSeconds -Sum).Sum
        if ($null -eq $cpuSec) { $cpuSec = ($procs | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum }
        # Bytes escritos (E/S de archivos y dispositivos) por los procesos de la app, acumulados desde su inicio.
        $wr = (Get-CimInstance Win32_Process | Where-Object { $ids.ContainsKey([int]$_.ProcessId) } | Measure-Object -Property WriteTransferCount -Sum).Sum
        if ($null -eq $first) { $first = @{ Cpu = $cpuSec; Time = Get-Date; Wr = $wr } }
        $last = @{ Cpu = $cpuSec; Time = Get-Date; Wr = $wr }
        # Independiente del idioma: WMI por PID (los contadores Get-Counter cambian de nombre según el idioma de Windows).
        $pidSet = @($procs | ForEach-Object { $_.Id })
        $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $pidSet -contains [int]$_.IDProcess }
        $ramMb = ($perf | Measure-Object -Property WorkingSetPrivate -Sum).Sum / 1MB
        if ($null -eq $ramMb -or $ramMb -le 0) { Write-Warning 'No se pudo leer la RAM privada'; $ramMb = 0.0 }
        $ramMax = [Math]::Max($ramMax, $ramMb); $ramSum += $ramMb; $n++
        Start-Sleep -Seconds 1
    }
    $elapsed = ($last.Time - $first.Time).TotalSeconds
    $cpu = ($last.Cpu - $first.Cpu) / $elapsed * 100
    "{0:N0} s, {1} muestras" -f $elapsed, $n
    "CPU:  {0:N2} % de un núcleo ({1:N2} % estilo Administrador de tareas, {2} núcleos)" -f $cpu, ($cpu / $cores), $cores
    "RAM:  {0:N1} MB promedio, {1:N1} MB máximo (private working set)" -f ($ramSum / [Math]::Max($n,1)), $ramMax
    $wrBytes = $last.Wr - $first.Wr
    "Disco: {0:N0} bytes escritos en la ventana (contador WriteTransferCount; el presupuesto es 0)" -f $wrBytes
    $ok = $true
    if ($wrBytes -gt 0) { "FALLA: $wrBytes bytes escritos a disco"; $ok = $false }
    if ($cpu -ge $MaxCpu)    { "FALLA: CPU $([Math]::Round($cpu,2)) % >= $MaxCpu %"; $ok = $false }
    if ($ramMax -ge $MaxRamMb) { "FALLA: RAM $([Math]::Round($ramMax,1)) MB >= $MaxRamMb MB"; $ok = $false }
    if ($ok) { 'OK: CPU y RAM dentro del presupuesto' } else { exit 1 }
}
finally {
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}

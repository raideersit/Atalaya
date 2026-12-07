<#
 Mide el consumo de un proceso en Windows frente al presupuesto de PerfDash.
 Uso:  .\scripts\measure.ps1 -Exe .\target\release\perfdash.exe -Seconds 300
 Definiciones (docs/ARQUITECTURA.md §1):
   CPU = % de UN núcleo (el Administrador de tareas divide por el nº de núcleos).
   RAM = suma de "Working Set - Private" de todos los procesos de la app.
 NOTA: script sin probar todavía en Windows 10; se verifica en la Fase 1 en ese equipo.
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [int]$Seconds = 300,
    [double]$MaxCpu = 2.0,
    [double]$MaxRamMb = 80.0
)
$ErrorActionPreference = 'Stop'

$proc = Start-Process -FilePath $Exe -PassThru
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
        if ($null -eq $first) { $first = @{ Cpu = $cpuSec; Time = Get-Date } }
        $last = @{ Cpu = $cpuSec; Time = Get-Date }
        $names = $procs | ForEach-Object { $_.ProcessName } | Sort-Object -Unique
        $ramMb = 0.0
        foreach ($name in $names) {
            $samples = (Get-Counter "\Process($name*)\Working Set - Private" -ErrorAction SilentlyContinue).CounterSamples
            $ramMb += ($samples | Measure-Object -Property CookedValue -Sum).Sum / 1MB
        }
        $ramMax = [Math]::Max($ramMax, $ramMb); $ramSum += $ramMb; $n++
        Start-Sleep -Seconds 1
    }
    $elapsed = ($last.Time - $first.Time).TotalSeconds
    $cpu = ($last.Cpu - $first.Cpu) / $elapsed * 100
    "{0:N0} s, {1} muestras" -f $elapsed, $n
    "CPU:  {0:N2} % de un núcleo ({1:N2} % estilo Administrador de tareas, {2} núcleos)" -f $cpu, ($cpu / $cores), $cores
    "RAM:  {0:N1} MB promedio, {1:N1} MB máximo (private working set)" -f ($ramSum / [Math]::Max($n,1)), $ramMax
    "Disco: revisar con Process Monitor (filtro Operation = WriteFile, Process = app); el presupuesto es 0."
    $ok = $true
    if ($cpu -ge $MaxCpu)    { "FALLA: CPU $([Math]::Round($cpu,2)) % >= $MaxCpu %"; $ok = $false }
    if ($ramMax -ge $MaxRamMb) { "FALLA: RAM $([Math]::Round($ramMax,1)) MB >= $MaxRamMb MB"; $ok = $false }
    if ($ok) { 'OK: CPU y RAM dentro del presupuesto' } else { exit 1 }
}
finally {
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}

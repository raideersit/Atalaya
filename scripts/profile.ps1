<#
 Reparte el consumo de Atalaya por hilo en Windows y, con -Attribute, mide cada widget solo.
 Equivale a scripts/profile-threads.py + scripts/attribute.sh de Linux.

 Uso:
   .\scripts\profile.ps1 -Exe .\target\release\atalaya.exe                 # una medición (60 s)
   .\scripts\profile.ps1 -Exe .\target\release\atalaya.exe -Attribute      # cada widget solo

 Columnas: CPU en % de UN núcleo por hilo (el Administrador de tareas divide por el nº de
 núcleos) y cambios de contexto por segundo (despertares), promediados cada 2 s.
 Usa --config con archivos temporales: no toca las preferencias del usuario.

 NOTA: script sin probar todavía en Windows 10; se verifica en el equipo con Windows 10 (docs/FASE6.md).
 Deja el equipo en reposo mientras corre.
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [int]$Seconds = 60,
    [switch]$Attribute
)
$ErrorActionPreference = 'Stop'
$Widgets = 'cpu', 'memory', 'gpu', 'thermal', 'disk', 'network', 'ping', 'fps', 'game_fps', 'self_diag'
$Tmp = Join-Path $env:TEMP "atalaya-profile-$PID"
New-Item -ItemType Directory -Force -Path $Tmp | Out-Null

function New-Config([string]$Name, [string[]]$On, [bool]$Compact) {
    $f = Join-Path $Tmp "$Name.toml"
    $lines = @("compact = $($Compact.ToString().ToLower())", '[widgets]')
    foreach ($w in $Widgets) { $lines += "$w = $(($On -contains $w).ToString().ToLower())" }
    Set-Content -Path $f -Value $lines -Encoding ASCII
    return $f
}

function Get-ThreadCpu([int]$ProcId) {
    $h = @{}
    foreach ($t in (Get-Process -Id $ProcId).Threads) { $h[$t.Id] = $t.TotalProcessorTime.TotalSeconds }
    return $h
}

function Measure-Config([string]$Label, [string]$Config) {
    Write-Host "== $Label"
    $p = Start-Process -FilePath $Exe -ArgumentList '--config', "`"$Config`"" -PassThru
    try {
        Start-Sleep -Seconds 6
        $before = Get-ThreadCpu $p.Id
        $t0 = Get-Date
        $switches = @{}; $n = 0
        while (((Get-Date) - $t0).TotalSeconds -lt $Seconds) {
            Start-Sleep -Seconds 2
            try {   # cambios de contexto por hilo, por segundo (mejor esfuerzo)
                Get-CimInstance Win32_PerfFormattedData_PerfProc_Thread -Filter "IDProcess=$($p.Id)" |
                    ForEach-Object { $switches[[int]$_.IDThread] += [double]$_.ContextSwitchesPersec }
                $n++
            } catch { }
        }
        $dt = ((Get-Date) - $t0).TotalSeconds
        $after = Get-ThreadCpu $p.Id
        $rows = foreach ($tid in $after.Keys) {
            $cpu = ($after[$tid] - $(if ($before.ContainsKey($tid)) { $before[$tid] } else { 0 })) / $dt * 100
            [pscustomobject]@{
                Hilo = $tid
                'CPU %' = [Math]::Round($cpu, 2)
                'Despertares/s' = if ($n -gt 0 -and $switches.ContainsKey($tid)) { [Math]::Round($switches[$tid] / $n, 1) } else { 'N/D' }
            }
        }
        $rows | Sort-Object 'CPU %' -Descending | Select-Object -First 8 | Format-Table -AutoSize
        '{0}: {1:N2} % de un núcleo en total ({2:N0} s)' -f 'TOTAL', ($rows | Measure-Object 'CPU %' -Sum).Sum, $dt
    }
    finally {
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    }
}

try {
    if ($Attribute) {
        Measure-Config 'ningún widget (solo la ventana)' (New-Config 'none' @() $false)
        foreach ($w in 'cpu', 'memory', 'gpu', 'thermal', 'disk', 'network', 'ping', 'fps', 'self_diag') {
            Measure-Config "solo $w" (New-Config $w @($w) $false)
        }
        Measure-Config 'por defecto (8 widgets)' (New-Config 'def' @('cpu', 'memory', 'gpu', 'thermal', 'disk', 'network', 'ping', 'fps') $false)
        Measure-Config 'compacto' (New-Config 'comp' @('cpu', 'memory', 'gpu', 'thermal', 'ping') $true)
    }
    else {
        Measure-Config 'por defecto (8 widgets)' (New-Config 'def' @('cpu', 'memory', 'gpu', 'thermal', 'disk', 'network', 'ping', 'fps') $false)
    }
}
finally {
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}

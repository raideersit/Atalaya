# Guía de configuración del consumo

Presupuesto de Atalaya: **< 2 % de un núcleo con el panel completo, < 1 % en compacto, < 80 MB de RAM y 0 escrituras a disco** en uso normal. La CPU se mide en % de **un núcleo** (más estricto que el Administrador de tareas) y la RAM como PSS (Linux) o *private working set* (Windows).

## Cómo bajar aún más el consumo
- **Modo compacto** (botón *Compacto*): un widget pequeño con lo esencial y muestreo de 5 s.
- **Apaga los widgets que no uses** (botón *Widgets*): lo desactivado **no se consulta**. Los más caros son Memoria, GPU y Disco; Temperaturas es costosa en Linux (se relee cada 10 s lo lento) y en Windows consulta a LibreHardwareMonitor (≈0,5 % de un núcleo extra en *su* proceso).
- **Vista de gráficos** cuesta algo más que la de **anillos** (ver `docs/INTERFAZ-ANILLOS.md`).
- **Oculta o minimizada:** Atalaya pausa la interfaz y baja el muestreo a segundo plano (≈0,02 % de un núcleo).
- **Autodiagnóstico** (apagado por defecto): muestra el CPU y la RAM propios.

## Intervalos de muestreo
Fijos por modo: **1 s** con el panel visible, **5 s** en compacto, **pausa o 10 s** en segundo plano (el ping, cada 5 s). Lo que se puede configurar es qué widgets están activos y a qué hosts se hace ping.

## Archivo de preferencias
`~/.config/atalaya/config.toml` (o `$XDG_CONFIG_HOME`) en Linux; `%APPDATA%\atalaya\config.toml` en Windows. Se reescribe solo al cambiar algo en el panel (única escritura a disco).
```toml
theme = "system"   # system | light | dark
view = "rings"     # rings | graphs
show_ips = true    # false para ocultar las IP al compartir capturas
compact = false
ping_hosts = ["1.1.1.1", "8.8.8.8"]   # solo IP, máximo unos pocos (cada uno cuesta un paquete cada 5 s)

[widgets]
cpu = true
memory = true
gpu = true
thermal = true
disk = true
network = true
ping = true
fps = true
game_fps = false   # FPS de otro programa: apagado por defecto
self_diag = false
```

## Medir el consumo
| Sistema | Total | Por hilo y por widget |
|---|---|---|
| Linux | `scripts/measure.sh` | `scripts/profile-threads.py`, `scripts/attribute.sh` |
| Windows | `scripts\measure.ps1 -Exe …\atalaya.exe` | `scripts\profile.ps1 -Exe … [-Attribute]` |

Opciones útiles de Atalaya para medir sin tocar tus preferencias: `--config RUTA`, `--mode=compact|background`, `--snapshot=SEG:RUTA.ppm` (imagen de la propia ventana).

## Cifras medidas
| | Fedora (Ryzen 3 4300U) | Windows 10 (GTX 1050) |
|---|---|---|
| Visible, por defecto | 0,57–0,75 % · ~11 MB | 0,37 % · 29 MB |
| Compacto | 0,09–0,12 % | 0,06 % |
| Oculta | 0,02 % | — |
| Escrituras a disco | 0 | 0 |

Fuentes: `docs/FASE6.md`, `docs/INTERFAZ-ANILLOS.md` y `docs/PRUEBAS-MANUALES.md`. La RAM en Windows incluye todos los widgets y es la de Windows (*private working set*), no comparable 1:1 con el PSS de Linux.

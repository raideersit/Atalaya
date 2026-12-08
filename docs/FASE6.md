# Fase 6 — Optimización y medición de consumo

**Estado: CERRADA en Fedora (KDE Plasma, Wayland): optimizada, medida de forma formal y con la prueba de memoria completa; el presupuesto se cumple con holgura. Pendiente solo lo del equipo con Windows 10.**

## Método
No hay `perf`, `strace` ni `valgrind` en el equipo, así que se perfiló con lo que sí hay y se midió cada hipótesis antes de tocar nada:
1. **Por hilo** (`scripts/profile-threads.py`): CPU y despertares por hilo desde `/proc/PID/task/*`.
2. **Por widget** (`scripts/attribute.sh`): Atalaya con cada widget solo y los demás apagados, 60 s por configuración, todo con `--config` para no tocar las preferencias.
3. **Por fuente** (`cargo run --release -p atalaya-sensors --example cost`): CPU del hilo y tiempo de reloj por muestra de cada fuente, y su coste sostenido como % de un núcleo.
4. **En Rust**: un benchmark de `view::build_cards` con el historial lleno (`cargo test --release -p atalaya view::tests::bench -- --ignored --nocapture`).
5. **Experimentos de variación**: sin gráficos, con la mitad de puntos, con la ventana más pequeña.
6. **Prueba de fuga de memoria** de 25 minutos.

## Dónde se iba el consumo (antes de optimizar, visible por defecto: 0,73–0,75 %)
| Hilo | CPU | Qué es |
|---|---|---|
| `atalaya` (interfaz) | 0,43–0,45 % | Texto, layout, dibujado y entrega de cada cuadro a Wayland |
| `atalaya-collect` | 0,30 % | El recolector: 0,20 % solo del widget de temperaturas |
| `smithay-clipboard`, `blocking-1`, `async-io`, `zbus` | ~0 % | Hilos internos de Slint; ~5,6 despertares/s entre todos |

Atribución por widget (CPU de la interfaz + del recolector, cada uno solo):

| Widget solo | Interfaz | Recolector |
|---|---|---|
| Ninguno (solo la ventana) | 0,00 % | 0,00 % |
| CPU, Memoria, GPU, Disco o Red (cada uno, con gráfico a 1 s) | 0,12–0,15 % | 0,02–0,03 % |
| **Temperaturas** | 0,07 % | **0,23 %** |
| Ping (cada 5 s) | 0,02 % | 0,00 % |
| FPS de Atalaya | 0,02 % | 0,02 % |
| Autodiagnóstico | 0,05 % | 0,07 % |

Coste por fuente y muestra (herramienta `cost`):

| Fuente | CPU por muestra | Reloj por muestra | Cada | Coste sostenido |
|---|---|---|---|---|
| **thermal** | **4 082 µs** | **27 800 µs** (peor 60 770) | 2 s | **0,204 %** |
| gpu | 294 µs | 295 µs | 1 s | 0,029 % |
| cpu_cores | 107 µs | 107 µs | 1 s | 0,011 % |
| cpu | 81 µs | 82 µs | 1 s | 0,008 % |
| memory / disk / network | 35–47 µs | 33–45 µs | 1 s | ≤ 0,005 % |
| ping | 20 µs | 17 µs | 5 s | ~0 % |
| self_stat (apagada) | 141 µs | 142 µs | — | — |

## Correcciones
1. **Temperaturas: de 0,20 % a ~0,04 %.** Las lecturas lentas son los ventiladores del `hp` por ACPI (~1 ms de CPU cada uno), `acpitz` (~0,5 ms) y el NVMe (un comando SMART, ~4,6 ms de reloj); los sensores de CPU y GPU cuestan 3–4 µs. `probe()` mide cada sensor (dos lecturas, cronometra la segunda) y marca como lento el que tarda 250 µs o más. Los lentos se releen cada 10 s y conservan su último valor entre medias; la temperatura de CPU sigue cada 2 s. `idle()` fuerza una relectura tras una pausa. Probado con un sysfs falso. Contrapartida: un ventilador, o la temperatura del disco o de la placa, puede mostrar un valor de hasta 10 s de antigüedad.
2. **Preparar los gráficos: de 831 µs a 113 µs por actualización.** Lo caro era formatear 6 600 números decimales por llamada. Ahora las coordenadas son enteras (espacio de dibujo 301 × 1000, 0,1 px de resolución) y se usa el `lineto` implícito de SVG tras la `M`: cada punto son dos enteros. El texto de los gráficos baja de 34,2 KB a 20,6 KB (−40 %), que también es menos que analizar y comparar en la interfaz. Verificado con una captura real: se dibuja igual.
3. **Autodiagnóstico**: la CPU propia se sigue leyendo en cada muestra (cuesta ~10 µs), pero el PSS, que recorre las páginas del proceso (~140 µs), solo cada 10 s.

### Probado y descartado
- **Quitar los gráficos**: la interfaz baja de 0,45 % a 0,33 %. Los gráficos solo pesan unos 0,12 %; el resto es texto, layout y dibujado de las tarjetas.
- **Reducir los gráficos a la mitad de puntos** (tomando el máximo de cada par, para no perder picos): baja de 0,45 % a 0,42 %. No compensa perder resolución.

## Resultado
### Antes y después, con el mismo método (CPU por hilo desde `/proc`, 60 s, Fedora)
| Escenario | Antes | Después | Despertares/s (antes → después) |
|---|---|---|---|
| Visible por defecto (8 widgets) | 0,73–0,75 % | **0,52 % y 0,53 %** (dos corridas) | 12,1 → 10,3 |
| Recolector, por defecto | 0,30 % | **0,10 %** | — |
| Temperaturas solo | 0,30 % (0,23 recolector + 0,07 interfaz) | **0,10–0,12 %** (0,05 + 0,05–0,07) | 8,0 → 6,4 |
| Compacto (CPU, RAM, GPU, temperatura, ping) | 0,13 % | **0,05 %** | 4,4 → 3,0 |
| Ventana de 340 × 420 (por defecto) | — | 0,38 % | 10,2 |

La interfaz se queda en 0,42 % (sin cambios), así que toda la mejora viene del recolector.

### Medición formal (`atalaya-bench`, Fedora, release)
| Escenario | CPU (% de un núcleo) | RAM (PSS) | Escrituras | Presupuesto |
|---|---|---|---|---|
| Visible, 8 widgets por defecto | **0,59 / 0,73 / 0,75 %** (tres corridas de 120–300 s) | 10,8–11,7 MB | 0 | < 2 % / < 80 MB / 0 |
| Compacto, 300 s | **0,09 %** | 11,3 MB (máx. 12,0) | 0 | < 1 % |
| Oculta (minimizada), 120 s | **0,02 %** | 10,7 MB | 0 | mínimo |
| Visible, 10 widgets + MangoHud y vkcube, 120 s | **0,50 %** | 10,8 MB (máx. 11,1) | 0 | < 2 % |

- Frente a la Fase 5 (0,81–0,82 % visible, 0,13 % compacto), el visible baja unos 15 % y el compacto un 30 %. **La variación entre corridas es de ±0,1 %**, así que las mejoras pequeñas no se distinguen del ruido; las grandes (recolector 0,30 → 0,10 %) sí, y salen de la medición por hilo.
- **La primera pasada dio dos cifras absurdas** (oculta 0,31 %, 10 widgets 0,02 %) por una ventana que quedó minimizada entre escenarios. Se repitieron anotando los cambios de modo del recolector: al minimizar pasó a *Background* y al restaurar volvió a *Visible*. Esas cifras no se usan.

### Prueba de fuga de memoria: COMPLETA (25 min)
Los 10 widgets activos; 15 min visible, 5 minimizada y 5 restaurada; PSS cada 30 s.
- PSS: 11,2 MB al inicio, 11,6 MB a los 2 minutos y **plano en ~11,65 MB** el resto del tiempo (±0,05). Minimizada: 11,59 MB; restaurada: 11,60 MB.
- RSS plano en ~20,6 MB; **6 hilos y 44 descriptores constantes** durante los 25 minutos.
- **No hay fuga.** Todo el crecimiento (0,4 MB) ocurre en los primeros 2 minutos, mientras se llenan los historiales y las cachés.

## Lo que no se pudo resolver (y por qué)
La **interfaz** sigue siendo ~80 % del consumo visible (0,42 % de 0,52 %). Se sabe esto:
- Con la ventana a menos de la mitad de píxeles (340 × 420 en vez de 660 × 600) baja de 0,42 % a 0,28 %: **aproximadamente la mitad depende del área que se repinta** (dibujado y entrega del cuadro a Wayland) y la otra mitad es fija (texto, layout, propiedades).
- Sin un perfilador no se puede repartir más. `perf` (de `dnf install perf`) permitiría ver el detalle del hilo de la interfaz; el usuario decidió no instalarlo porque 0,52 % ya queda un 74 % por debajo del presupuesto. Queda anotado como posible mejora futura.
- Los despertares de `smithay-clipboard` (~3 por redibujo) dependen de la cadencia de cuadros de Slint; no se pueden reducir sin menos redibujos.

## Pendiente
1. **Equipo con Windows 10**, todo sin probar:
   - Perfilar con `scripts/profile.ps1 -Exe …\atalaya.exe` (y `-Attribute`): por hilo y por widget. **Hipótesis a contrastar**: el widget de temperaturas (LibreHardwareMonitor por WMI, marcado `Cost::Expensive`) y NVML/D3DKMT de la GPU serán los más caros del recolector. Si pasan de ~0,1 %, aplicar la misma idea: leerlos con intervalo propio más largo.
   - Medir los escenarios del presupuesto con `scripts/measure.ps1` y comparar con la tabla de Fedora.
   - Ver si en Windows el coste de la interfaz también se reparte mitad por área y mitad fija.
2. Perfilar el hilo de la interfaz con `perf` si se quiere bajar más de 0,52 %.
3. Repetir la prueba de fuga de memoria en Windows.

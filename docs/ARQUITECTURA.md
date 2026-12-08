# Atalaya — Arquitectura y presupuesto de consumo (Fase 0)

Este documento es la entrega de la Fase 0. Fija el stack, la estructura del repositorio, la interfaz común de métricas, la estrategia de muestreo y los riesgos conocidos. No contiene código: las firmas que aparecen son bocetos para la Fase 1.

Todas las cifras de consumo de este documento son **estimaciones**. Se confirman o se corrigen con mediciones reales al comenzar la Fase 1 (ver §2.3).

---

## 0. Equipos de referencia

| | Fedora (desarrollo principal) | Windows 10 (verificación) |
|---|---|---|
| CPU | AMD Ryzen 3 4300U, 4 núcleos / 4 hilos | por definir |
| GPU | Radeon integrada (`amdgpu`), 512 MB de VRAM reservada + GTT | por definir |
| RAM | 7,3 GB | por definir |
| Escritorio | KDE Plasma sobre **Wayland** | — |
| Sensores hwmon | `k10temp`, `amdgpu`, `nvme`, `hp` (2 ventiladores), `acpitz`, batería | — |
| Ping sin root | Sí (`net.ipv4.ping_group_range = 0 2147483647`) | `IcmpSendEcho2` no requiere admin |
| Herramientas que faltan | Rust/cargo, `sysstat` (pidstat), `perf` | por revisar |

Completar la columna de Windows al inicio de la Fase 1.

---

## 1. Presupuesto de consumo: cómo se mide

El presupuesto de `CLAUDE.md` es no negociable. Para que se pueda verificar, cada cifra tiene una definición exacta.

| Recurso | Límite | Cómo se mide |
|---|---|---|
| CPU, modo compacto | < 1 % | % de **un núcleo** (100 % = un núcleo completo, convención de `pidstat` y `top`). Promedio en una ventana de 5 min. |
| CPU, panel completo visible | < 2 % | Igual que arriba. |
| RAM en reposo | < 80 MB | Suma de **todos** los procesos de la app. Linux: PSS de `/proc/PID/smaps_rollup`. Windows: *private working set*. |
| Escrituras a disco | 0 en uso normal | Linux: `write_bytes` de `/proc/PID/io` no cambia. Windows: Process Monitor o el contador de bytes de escritura del proceso. |

Notas:
- **El % de un núcleo es más estricto** que el % que muestra el Administrador de tareas de Windows, que divide por el número de núcleos. En el equipo de Fedora (4 núcleos), 1 % del Administrador de tareas equivale a 4 % de un núcleo. Los informes muestran las dos cifras para evitar confusiones.
- **RSS no se usa** porque cuenta las bibliotecas compartidas completas y exagera el consumo real.
- La única escritura permitida es guardar la configuración cuando el usuario la cambia. No hay logs a archivo: solo `stderr`, en nivel `warn`.

---

## 2. Stack

### 2.1 Comparación

Escenario: panel completo visible, actualizando a 1 Hz, sin otra actividad.

| Opción | RAM en Fedora | RAM en Windows 10 | CPU (% de 1 núcleo) | ¿Cumple el presupuesto? |
|---|---|---|---|---|
| Electron | 150–300 MB | 150–250 MB | 1–4 % | No |
| **Tauri 2** (stack por defecto de `CLAUDE.md`) | 95–175 MB: proceso Rust + GTK 25–35, `WebKitWebProcess` 60–120, `WebKitNetworkProcess` 10–20 | 70–130 MB: 4 a 6 procesos `msedgewebview2` | 1–3 %: JS, layout, composición e IPC en JSON | En Linux **no**. En Windows, al límite |
| egui / eframe (OpenGL) | 40–90 MB (carga el driver GL) | 40–80 MB | 0,5–2 % (modo inmediato: repinta todo el cuadro) | Dudoso |
| **Rust + Slint, renderizador por software** | **12–30 MB**, un solo proceso | **12–30 MB** | **0,1–0,5 %** (repinta solo las regiones que cambian) | **Sí, con margen** |

Coste estimado del propio recolector (común a todas las opciones): leer unos 20 archivos de `/proc` y sysfs con descriptores ya abiertos cuesta entre 50 y 200 µs por tick, menos de 0,05 % de un núcleo a 1 Hz. Las llamadas a NVML son del orden de decenas de µs cada una.

### 2.2 Decisión: Rust + Slint

Se reemplaza la capa de interfaz de Tauri por Slint. El backend sigue siendo Rust, como pedía el stack por defecto.

Motivos:
- El riesgo ya anotado en `CLAUDE.md` se confirma: con WebKitGTK, Tauri pasa los 80 MB en Fedora solo con la interfaz.
- Slint corre en un solo proceso, sin WebView. No depende de WebView2 en Windows ni de WebKitGTK en Fedora.
- Con el **renderizador por software** la interfaz no carga el driver de la GPU. Eso ahorra memoria y evita que la app altere la medición de GPU que ella misma muestra.
- El *partial rendering* de Slint repinta solo lo que cambió, que es lo que exige la regla de "interfaz liviana".

Piezas que acompañan a Slint:

| Necesidad | Elección |
|---|---|
| Gráficos en vivo | `Path` de Slint (equivale a un SVG simple) generado desde los búferes circulares. Si resulta caro, `SharedPixelBuffer` dibujado desde Rust. Se decide midiendo en la Fase 5. |
| Bandeja del sistema | Linux: `ksni` (StatusNotifierItem por D-Bus, sin cargar GTK). Windows: `tray-icon`. |
| GPU NVIDIA | `nvml-wrapper`, con carga dinámica de la biblioteca. |
| Instalador de Windows | `cargo-packager` (NSIS o WiX), generado en un runner de Windows. |
| AppImage y RPM | `cargo-packager` para AppImage y `cargo-generate-rpm` para RPM. |
| Fuente tipográfica | Una fuente incluida en el binario, para que el texto se vea igual en ambos sistemas. |

Licencia de Slint: se puede usar con la licencia *Royalty-free 2.0* (gratuita para aplicaciones de escritorio, exige una atribución visible) o con GPLv3. Hay que elegir antes de publicar (riesgo R8).

Descartes:
- **Electron**: entre 2 y 4 veces el límite de RAM.
- **Tauri 2**: no cumple la RAM en Linux.
- **egui**: modo inmediato y driver GL cargado; peor relación consumo/beneficio que Slint.

### 2.3 Salvaguarda: medir antes de construir

La regla 7 de `CLAUDE.md` pide medir, no suponer. Por eso la **primera tarea de la Fase 1** es construir una ventana mínima con Slint y otra con Tauri, cada una con una etiqueta que cambia una vez por segundo, y medirlas en Fedora y en Windows con el método de §1.

Criterio de corte: si la ventana mínima de Slint usa más de **40 MB** o más de **0,3 %** de un núcleo, se revisa esta decisión antes de seguir con la Fase 1.

---

## 3. Estructura del repositorio

```
atalaya/
├─ Cargo.toml                 # workspace
├─ crates/
│  ├─ core/                   # sin código de SO: Snapshot, RingBuffer, Config, Scheduler, trait Source
│  ├─ sensors/
│  │  └─ src/
│  │     ├─ linux/            # cpu.rs, mem.rs, disk.rs, net.rs, hwmon.rs
│  │     ├─ windows/          # cpu.rs, mem.rs, disk.rs, net.rs, temps_lhm.rs
│  │     ├─ gpu/              # nvml.rs (ambos SO), amd_sysfs.rs, intel_sysfs.rs, d3dkmt.rs (Windows)
│  │     ├─ ping/             # icmp_linux.rs, icmp_windows.rs
│  │     ├─ fps/              # presentmon.rs, mangohud.rs (feature opcional, desactivada)
│  │     └─ selfstat.rs       # autodiagnóstico: CPU y RAM de la propia app
│  ├─ app/                    # binario: interfaz Slint (ui/*.slint), bandeja, ciclo de vida y visibilidad
│  └─ bench/                  # atalaya-bench: mide un PID externo y lo compara con el presupuesto
├─ scripts/                   # measure.sh (Fedora), measure.ps1 (Windows)
├─ packaging/                 # rpm/, appimage/, windows/
├─ docs/
│  └─ ARQUITECTURA.md
└─ .github/workflows/ci.yml   # compila y corre los tests en Linux y Windows
```

Dependencias entre crates:
- `app` depende de `core` y de `sensors`, pero **la interfaz solo usa tipos de `core`**. No sabe en qué sistema corre (regla técnica 1).
- `sensors` elige el adaptador con `#[cfg(target_os = "...")]`. No hay `if` de sistema operativo fuera de `sensors`.
- `core` no tiene dependencias de sistema y se prueba con tests unitarios en cualquier plataforma.

---

## 4. Interfaz común de métricas

### 4.1 Snapshot

- `Snapshot` es una estructura de tamaño fijo, preasignada al arrancar.
- Cada valor es un `Option<T>`. `None` se muestra como **"N/D"**. Nunca se rellena un valor que el sistema no expone (regla técnica 2).
- Los vectores que dependen del hardware (núcleos, GPUs, sensores de temperatura, ventiladores, hosts de ping) se dimensionan una sola vez al detectar el hardware. **Cero asignaciones de memoria por muestra.**

Contenido:

| Grupo | Campos |
|---|---|
| CPU | uso total, uso por núcleo, frecuencia (por núcleo o media), temperatura |
| Memoria | usada, disponible, total, swap usada y total |
| GPU (una por adaptador) | uso, VRAM usada y total, GTT usada (APU), temperatura, frecuencia, ventilador |
| Térmico | lista de sensores (etiqueta, tipo: disco/placa/otro, °C) y ventiladores (etiqueta, RPM) |
| Disco | bytes/s de lectura y de escritura |
| Red | bytes/s de subida y de bajada |
| Ping (por host) | latencia, jitter, % de pérdida |
| FPS | redibujos/s de la app; FPS externos y proceso de origen (si el módulo está activo) |
| Autodiagnóstico | CPU (% de un núcleo) y RAM (PSS o private WS) de la propia app |

### 4.2 Trait de fuente (boceto)

```
trait Source {
    fn id(&self) -> SourceId;
    fn probe(&mut self) -> Capabilities;               // qué existe en este equipo; se llama una vez
    fn cost(&self) -> Cost;                            // Barato | Medio | Caro
    fn sample(&mut self, now: Instant, out: &mut Snapshot); // escribe solo sus campos
}
```

- `probe()` abre los descriptores y las conexiones que la fuente va a reutilizar. Lo que no existe queda marcado y **no se vuelve a consultar**.
- `cost()` decide en qué modos corre la fuente (§5).
- Fuentes: `Cpu`, `Memory`, `Disk`, `Network`, `Gpu(n)`, `Thermal`, `Ping`, `Fps`, `SelfStat`.
- Las tasas (CPU %, disco, red) se calculan con la diferencia entre dos lecturas dividida por el tiempo monotónico real que pasó entre ellas. Así, cambiar de modo o de intervalo no distorsiona los valores.

### 4.3 Historial

- `RingBuffer<f32, N>` de tamaño fijo por serie: 300 puntos, unos 5 minutos a 1 s.
- Unos 1,2 KB por serie; menos de 100 KB para todas las series.
- Es propiedad del recolector. La interfaz lo lee bajo un mutex que se mantiene solo durante la copia.
- Vive solo en memoria. No se guarda a disco.

### 4.4 Fuentes por sistema

Ninguna lanza un proceso externo por muestra. Todas mantienen abiertas sus conexiones o descriptores.

| Métrica | Fedora | Windows 10 |
|---|---|---|
| CPU total y por núcleo | `/proc/stat` (descriptor abierto, `pread`) | `NtQuerySystemInformation` |
| Frecuencia de CPU | `cpufreq/scaling_cur_freq` | PDH `% Processor Performance` × frecuencia base, con la consulta abierta |
| RAM y swap | `/proc/meminfo` | `GlobalMemoryStatusEx` |
| Disco | `/proc/diskstats` | PDH `PhysicalDisk(_Total)`, consulta abierta |
| Red | `/proc/net/dev` | `GetIfTable2` |
| GPU NVIDIA | NVML (`libnvidia-ml.so.1`), inicializado una vez | NVML (`nvml.dll`) |
| GPU AMD | sysfs: `gpu_busy_percent`, `mem_info_vram_*`, `mem_info_gtt_*`, hwmon `amdgpu` | D3DKMT: uso, memoria y temperatura (`ADAPTERPERFDATA`) |
| GPU Intel | sysfs: frecuencia. Uso solo con la PMU de `perf` si está permitida; si no, N/D | D3DKMT |
| Temperatura de CPU | hwmon `k10temp`, `coretemp` o `zenpower` | Solo si LibreHardwareMonitor está corriendo aparte: WMI `root\LibreHardwareMonitor` con conexión persistente. Si no, N/D |
| Disco, placa y ventiladores | hwmon: `nvme`, `drivetemp`, `nct6775`, `it87`, drivers de fabricante (como `hp`). Lecturas lentas (≥ 250 µs): cada 10 s, no cada 2 s | LibreHardwareMonitor por WMI. NVMe con `IOCTL_STORAGE_QUERY_PROPERTY` (falta verificar que funcione sin admin) |
| Ping | socket ICMP `SOCK_DGRAM` sin root | `IcmpSendEcho2`, sin admin |
| Autodiagnóstico | `/proc/self/stat`, `/proc/self/smaps_rollup` | `GetProcessTimes`, `GetProcessMemoryInfo` |

En Linux se lee `/proc` y sysfs directamente en vez de usar `sysinfo`: permite reutilizar descriptores y no asignar memoria en cada muestra. En Windows, `sysinfo` puede usarse donde simplifique, pero nunca con enumeración de procesos.

Ninguna fuente exige administrador o root. Las que solo funcionan con permisos extra (temperaturas de CPU en Windows vía LibreHardwareMonitor, uso de GPU Intel en Linux, FPS con PresentMon) muestran N/D sin ellos y lo explican en la configuración.

---

## 5. Hilo recolector y muestreo adaptativo

### 5.1 Un solo hilo

El recolector es un único hilo con este ciclo:

1. Espera hasta el próximo tick o un comando de control (`recv_timeout` sobre un canal).
2. Muestrea solo las fuentes a las que les toca en este tick.
3. Escribe en los búferes circulares.
4. Si la interfaz está visible, le envía lo que cambió con `slint::invoke_from_event_loop`.

> **Cambio respecto al diseño de la Fase 0 (Fase 4).** Se había previsto esperar con `poll()` / `WaitForMultipleObjects` para que cada respuesta de ping despertara al recolector en el momento exacto. No hace falta: el tiempo de llegada lo registra el sistema (en Linux, el sello del kernel `SO_TIMESTAMPNS`; en Windows, `IcmpSendEcho2` mide el tiempo él mismo). La respuesta se recoge en la muestra siguiente sin perder precisión, así que no hay despertares extra ni un segundo hilo (§5.3).

**Coalescencia**: todos los intervalos son múltiplos del tick base y están alineados. Hay una sola activación por tick, aunque haya varias fuentes.

### 5.2 Intervalos por modo (valores por defecto, todos configurables)

| Fuente | Panel visible | Compacto | Segundo plano |
|---|---|---|---|
| CPU total, RAM | 1 s | 5 s | 10 s (alimenta el tooltip de la bandeja) o pausa |
| CPU por núcleo, frecuencia | 1 s | apagado (el widget compacto no los muestra) | apagado |
| Disco, red | 1 s | apagado | apagado |
| GPU | 1 s | 5 s | apagado |
| Temperaturas, ventiladores | 2 s | 5 s (para la temperatura de CPU) | apagado |
| Ping | 5 s | 5 s | apagado (opcional: 30 s) |
| FPS de la propia app | 1 s | apagado | apagado |
| FPS de un juego | apagado por defecto; 1 s si se activa | apagado | apagado |
| Autodiagnóstico de Atalaya | apagado por defecto; 2 s si se activa | apagado | apagado |

Reglas:
- El modo compacto solo consulta lo que el widget compacto muestra: CPU total y su temperatura, RAM, GPU y ping.
- Cada fuente se puede desactivar. Una fuente desactivada no se consulta y no tiene descriptores abiertos.
- **Segundo plano**: minimizada, oculta o en la bandeja. La interfaz deja de recibir datos y no redibuja.

### 5.3 Ping

- Hosts por defecto: `1.1.1.1` y `8.8.8.8`. Configurables, solo como direcciones IP: resolver nombres bloquearía el hilo recolector.
- Un paquete ICMP pequeño (carga de 32 bytes) por host cada 5 s. Sin root ni administrador: socket ICMP `SOCK_DGRAM` en Linux, `IcmpSendEcho2` en Windows.
- Latencia: en Linux, sello de llegada del kernel (`SO_TIMESTAMPNS`) menos la hora de envío en el mismo reloj; en Windows, el tiempo que mide el propio sistema (resolución de 1 ms). Una respuesta sin sello fiable se descarta sin contarla como pérdida.
- Lo enviado antes de una suspensión del equipo no se cuenta como pérdida.
- Jitter: media de la diferencia absoluta entre latencias consecutivas.
- Pérdida: porcentaje de paquetes sin respuesta dentro de un timeout de 2 s, sobre los últimos 60 envíos (5 min).

### 5.4 Configuración

- Archivo TOML en `~/.config/atalaya/config.toml` (Fedora, o `$XDG_CONFIG_HOME`) y `%APPDATA%\atalaya\config.toml` (Windows).
- Se escribe solo cuando el usuario cambia algo (tema, un widget, modo compacto): en un archivo temporal que luego se renombra. El uso normal no toca el disco.
- Contenido: `theme` (`system`/`light`/`dark`), `compact`, `ping_hosts` y la sección `[widgets]` con un interruptor por widget. Un widget apagado apaga las fuentes que solo él usa: no se consultan.
- El lector es propio y tolerante (sin la crate `toml`): lo que no entiende lo ignora, así un archivo editado a mano o de otra versión nunca impide arrancar.
- `--config RUTA` usa otro archivo, sin tocar el del usuario (para pruebas y mediciones).

---

## 6. FPS: límites honestos

No existe una API universal para leer los FPS de otros programas. Esto se repasa de nuevo con más detalle antes de construir la Fase 4.

- **FPS propios**: redibujos por segundo reales de Slint. Como la interfaz solo redibuja cuando algo cambia, a 1 Hz el valor será cerca de 1. Es correcto, no un fallo.
- **Windows, PresentMon**:
  - Se basa en ETW. Requiere administrador o pertenecer al grupo *Performance Log Users*.
  - Al activar el módulo se lanza **un** proceso PresentMon de larga duración y se lee su salida por stdout. No se lanza un proceso por muestra.
  - Solo ve aplicaciones que presentan con DXGI, D3D o Vulkan.
  - No se garantiza cómo reaccionan los anticheats.
- **Linux, MangoHud**:
  - El juego debe lanzarse con MangoHud (`mangohud %command%` o `MANGOHUD=1`).
  - Atalaya lee el log de MangoHud configurado en `$XDG_RUNTIME_DIR`, que es tmpfs: no hay escrituras a disco.
  - Sin MangoHud no hay FPS externo.
- En cualquier otro caso, el valor es N/D.
- El módulo viene **desactivado** por defecto y solo se activa a petición del usuario.

---

## 7. Riesgos

| # | Riesgo | Impacto | Mitigación |
|---|---|---|---|
| R1 | **Wayland no informa "minimizado"** a las aplicaciones. El escritorio de desarrollo es KDE en Wayland. | La app podría seguir trabajando minimizada. | **Resuelto en la Fase 5.** Medido en KDE Plasma/Wayland: al minimizar no llega `Occluded` ni `Resized`, solo `Focused(false)`; pero el compositor deja de enviar cuadros (0 `RedrawRequested` en 10 s, frente a 1 por segundo). Atalaya aprovecha eso: por cada actualización de datos pide un redibujo y arma un plazo de 3 s; si el cuadro no llega, pasa a segundo plano, y cualquier cuadro posterior la reactiva. Pausar al perder el foco no sirve, porque un panel de monitoreo se usa justo al lado de otra ventana. Se mantienen `Occluded` y `is_minimized()` para Windows y otros entornos. Detección medida: 4 s tras minimizar, reactivación inmediata al restaurar. |
| R2 | **Bandeja en GNOME**: necesita la extensión AppIndicator. | Sin icono de bandeja en GNOME. | En KDE y Windows funciona. Sin bandeja, minimizar equivale a pausa. |
| R3 | **Temperatura de CPU en Windows**: no hay API nativa sin driver. | N/D si el usuario no tiene LibreHardwareMonitor. | Leer LibreHardwareMonitor por WMI si está corriendo (con admin, aparte). Su driver ha tenido avisos de Windows Defender: documentarlo. |
| R4 | **Uso de GPU Intel en Linux**: requiere la PMU de `perf` (`perf_event_paranoid ≤ 0` o `CAP_PERFMON`). En el equipo de Fedora vale 2. | N/D por defecto. | Mostrar frecuencia, que sí está disponible, y documentar cómo habilitar el uso. |
| R5 | **GPU en Windows vía D3DKMT**: APIs poco documentadas. La temperatura requiere drivers WDDM recientes. | Algunos valores en N/D. | Detectar con `probe()` y degradar a N/D. |
| R6 | **Sensores de placa y ventiladores en Linux** dependen de módulos del kernel (`nct6775`, `it87` fuera del árbol) o del driver del fabricante. | N/D en algunos equipos. | Documentar los módulos y cómo cargarlos. |
| R7 | **APU**: la VRAM reservada es pequeña (512 MB en el equipo de Fedora); la GPU usa sobre todo GTT. | El dato de VRAM engaña. | Mostrar también GTT en APUs. |
| R8 | **Licencia de Slint**: Royalty-free con atribución o GPLv3. | Afecta la licencia de Atalaya. | Decidir antes de la Fase 7. |
| R9 | **Renderizado por software con HiDPI o ventana grande**: redimensionar repinta toda la ventana. | Picos breves de CPU. | Es raro. Medir en la Fase 5. |
| R10 | **Coste de PDH y WMI en Windows**. | Puede pasar el presupuesto. | Medir en la Fase 2. Si se pasa, usar APIs nativas directas. |
| R11 | **PresentMon y MangoHud**: permisos, anticheats y configuración del usuario fuera de nuestro control. | FPS externos no siempre disponibles. | Módulo opcional, desactivado por defecto, con N/D y explicación. |
| R12 | **Entorno de desarrollo incompleto**: faltan Rust, `sysstat` y `perf` en Fedora. | Bloquea la Fase 1. | Instalar `rustup`, `sysstat` y `perf` al inicio de la Fase 1. |
| R13 | **Windows 10 sin soporte de Microsoft** desde octubre de 2025. | Algunas APIs recientes pueden no estar. | Probar igual en Windows 10 y degradar con `probe()`. |
| R14 | **Las estimaciones de §2 pueden fallar**. | Decisión de stack equivocada. | Medición de ventanas mínimas al inicio de la Fase 1, con criterio de corte (§2.3). |
| R15 | **GPU dedicada en reposo (Windows, Optimus)**: consultar NVML o D3DKMT cada segundo podría impedir que la NVIDIA entre en reposo. En Linux ya se evita leyendo `runtime_status` antes. | Más consumo de batería por culpa de Atalaya. | Probar en el equipo con Windows 10 (Fase 3, pendiente). Si la despierta, detectar el estado de energía antes de leerla. |
| R16 | **Sensores caros por firmware**: en el portátil de Fedora cada lectura de ventilador `hp` cuesta ~1 ms de CPU (ACPI), `acpitz` ~0,5 ms y cada `nvme` bloquea ~4,6 ms (SMART). Medido: la fuente térmica costaba 4,1 ms de CPU y 28 ms de reloj por muestra, 0,20 % de un núcleo. | Una sola fuente gastaba más que todas las demás juntas. | **Mitigado en la Fase 6.** `probe()` cronometra cada sensor y marca como lento el que tarda 250 µs o más; los lentos se releen cada 10 s y conservan su valor entre medias (la temperatura de CPU sigue a 2 s). Coste: ~0,04 %. Contrapartida: ventiladores y temperaturas de disco o placa pueden tener hasta 10 s de antigüedad. En Windows (LibreHardwareMonitor por WMI) hay que medir y aplicar lo mismo si hace falta. |
| R17 | **Ahorro de energía del Wi-Fi**: con `power_save` activo (así está el portátil de Fedora), el punto de acceso retiene los paquetes y los entrega en ráfagas; la latencia sale alta, irregular y casi igual para todos los hosts. | La latencia refleja el Wi-Fi, no la red. Es un dato real, pero puede confundir. | Documentarlo en la ayuda del ping (Fase 9). Atalaya no cambia la configuración de red. |
| R18 | **API inestable de Slint** (`unstable-winit-030`) para contar los cuadros propios: el renderizador por software no tiene aviso de cuadro. | Una actualización de Slint podría romper el contador. | Fijada la versión 1.x en `Cargo.lock`. Si se rompe, los FPS propios quedan en N/D, el resto sigue. |
| R19 | **Registro de MangoHud en tmpfs**: crece mientras el juego corre (~0,7 MB por hora con `log_interval=500`: 2 filas de ~95 bytes por segundo) y ocupa RAM hasta cerrar sesión. | RAM del sistema, no de Atalaya. | Bajo; documentado. Atalaya no borra archivos del usuario. |
| R20 | **PresentMon**: sin probar; los argumentos dependen de la versión 2.x, necesita permisos de ETW y gasta CPU propia. La sesión ETW sobrevive si el proceso muere, por eso Atalaya pide cerrarla al detenerlo. | Módulo de FPS sin datos o con coste fuera del presupuesto. | Probar en el equipo con Windows 10. Medir el coste de PresentMon aparte del de Atalaya. |
| R21 | **El plazo de 3 s del detector de ventana oculta** puede dar un falso positivo si el sistema retrasa los cuadros de una ventana visible (equipo muy cargado, compositor en pausa). | Atalaya pasa a segundo plano estando visible. | Se corrige solo: cualquier cuadro (`RedrawRequested`) la reactiva y se vuelve a comprobar en el siguiente ciclo. Coste de un falso positivo: unos segundos sin actualizar. |
| R22 | **Bandeja del sistema**: no se implementó en la Fase 5. Slint 1.19 incluye un `SystemTrayIcon` propio que habría que evaluar antes que `ksni` + `tray-icon`. | Sin icono en la bandeja; minimizar es la forma de ocultar la ventana. | Decidir en una fase posterior con una medición de coste (RAM y CPU) del `SystemTrayIcon`. |
| R23 | **La interfaz es ~80 % del consumo visible** (0,42 % de 0,52 % en Fedora) y aproximadamente la mitad depende del área que se repinta (ventana a 0,36 × de píxeles: 0,42 % → 0,28 %). Sin perfilador no se pudo repartir más. | Es el margen de mejora que queda; el presupuesto (2 %) se cumple con holgura. | Si se quiere bajar más, perfilar el hilo de la interfaz con `perf` (símbolos con `strip = false`). Medir también en Windows. |
| R24 | **Hilos internos de Slint que despiertan solos** (`smithay-clipboard`, `blocking-1`, `async-io`, `zbus`): ~5,6 despertares/s casi sin CPU; los de `smithay-clipboard` siguen a los redibujos (~3 por cuadro). | Algo de consumo de batería por despertares. | No se pueden quitar sin cambiar de backend. Menos redibujos los reducen. |

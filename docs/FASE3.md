# Fase 3 — GPU y temperaturas

**Estado: implementada en Linux y Windows. Verificada y medida en Fedora (AMD). Pendiente: probar NVIDIA e Intel en el equipo con Windows 10, y el código de NVIDIA/Intel en Linux sobre hardware real.**

## Qué hay

### `crates/core`
- Dos fuentes nuevas: `SourceId::Gpu` (1 s visible, 5 s compacto, apagada en segundo plano) y `SourceId::Thermal` (2 s, 5 s, apagada). La térmica comparte el despertar de 1 s cada dos segundos; no añade despertares propios.
- `Snapshot`:
  - `gpus: Vec<Gpu>`: nombre, fabricante, estado de energía, uso, VRAM usada/total, memoria compartida usada/total (GTT en Linux), temperatura, frecuencia, ventilador (RPM y %).
  - `thermal`: sensores (etiqueta, tipo CPU/disco/placa/otro, °C) y ventiladores (RPM).
  - `cpu.temp_c`: la temperatura que se muestra como "CPU".
  - Desactivar una fuente vuelve sus lecturas a N/D y conserva nombres, etiquetas y totales.
- `History`: series nuevas para el uso de la primera GPU y la temperatura de CPU.

### `crates/sensors`, Linux
- `linux/hwmon.rs`: temperaturas y ventiladores de `/sys/class/hwmon`. Descriptores abiertos una vez, sin `lm_sensors` ni procesos.
  - Sensores ilegibles o con valores imposibles al arrancar (-273 °C, 255 °C) se descartan y no se vuelven a consultar.
  - CPU: se prefiere `Tdie` o `Package id 0` sobre `Tctl` (en Ryzen, `Tctl` puede llevar un desplazamiento).
  - Los chips de GPU (`amdgpu`, `nouveau`, `i915`, `xe`) se dejan a la fuente de GPU.
- `linux/gpu.rs`: GPUs por `/sys/bus/pci/devices` (clase `0x03`).
  - AMD (`amdgpu`): `gpu_busy_percent`, `mem_info_vram_*`, `mem_info_gtt_*`, y del hwmon de la tarjeta la temperatura, la frecuencia y el ventilador.
  - Intel (`i915`/`xe`): frecuencia y temperatura (si hay hwmon). El uso necesita la PMU de `perf`: N/D (riesgo R4).
  - NVIDIA (driver `nvidia`): NVML, solo si hay una NVIDIA presente. Con `nouveau` no se lista.
  - **Una GPU en reposo (`power/runtime_status = suspended`) no se lee**: leerla la despertaría y Atalaya alteraría el consumo que mide. Se muestra "en reposo". Los totales de memoria se leen la primera vez que la GPU está activa.
  - Nombre desde `pci.ids` (`/usr/share/hwdata/pci.ids` en Fedora), leído una vez al arrancar.
- `nvml.rs` (Linux y Windows): `nvml-wrapper` con carga dinámica de `libnvidia-ml.so.1` / `nvml.dll`. Sin driver de NVIDIA, no hace nada.

### `crates/sensors`, Windows (**sin probar en hardware**; ver "Pendiente")
- `windows/gpu.rs`: NVIDIA por NVML; Intel, AMD y otras por D3DKMT (la interfaz del Administrador de tareas). Sin admin, sin WMI, sin PDH.
  - Uso = % del motor más ocupado, con el tiempo de ejecución acumulado por motor.
  - Memoria dedicada y compartida por segmentos (`Aperture`).
  - Frecuencia del motor 0; temperatura y ventilador con `ADAPTERPERFDATA` (drivers WDDM 2.4+).
  - Se descarta "Microsoft Basic Render Driver" y, si NVML funciona, las NVIDIA por D3DKMT (no se duplican).
- `windows/thermal.rs`: temperaturas y ventiladores de LibreHardwareMonitor por WMI (`root\LibreHardwareMonitor`), con la conexión abierta una vez. Sin LHM, la fuente no existe (N/D).
- `win_math.rs`: cálculos puros de Windows (uso por motores, cadenas UTF-16, clasificación de sensores LHM), probados en cualquier sistema.

### `crates/app`
- La ventana provisional muestra GPU (o "en reposo"), temperatura de CPU, otros sensores y ventiladores. El panel real es la Fase 5.

## Verificado en Fedora (Ryzen 3 4300U, Radeon integrada Renoir, KDE Wayland)
- `cargo clippy --workspace --all-targets -- -D warnings`: limpio en Linux y con `--target x86_64-pc-windows-msvc` (el código de Windows compila y pasa clippy, pero no se ha ejecutado).
- `cargo test --workspace`: 60 tests (29 `core`, 26 `sensors`, 5 `bench`). Los de GPU y hwmon usan un sysfs falso: AMD, GPU en reposo que no se lee y se recupera al despertar, Intel sin uso, NVIDIA sin biblioteca (N/D), `nouveau` ignorado, orden numérico de `hwmonN`, `Tdie` sobre `Tctl`, sensores imposibles descartados.
- `cargo run -p atalaya-sensors --example probe` contra el hardware real, contrastado con `sensors` (lm_sensors) en el mismo momento:

| Dato | Atalaya | `sensors` / sysfs |
|---|---|---|
| GPU | "Renoir [Radeon Vega Series / Radeon Vega Mobile Series]", activa | `amdgpu-pci-0400`, `runtime_status = active` |
| Temperatura GPU | 37,0 °C | `edge: +37.0°C` |
| Uso GPU | 8 % | `gpu_busy_percent = 8` |
| VRAM / compartida (GTT) | 437 / 512 MB; 269 / 3641 MB | — |
| Frecuencia GPU | 400 MHz | — |
| Temperatura CPU | 43,6–45,2 °C (`Tctl`; este Ryzen no expone `Tdie`) | `Tctl: +42.0°C` (lectura unos segundos después) |
| Ventiladores `hp` | 0 y 0 RPM | `fan1: 0 RPM`, `fan2: 0 RPM` |
| Otros | `acpitz` 36 °C, `nvme` 23,9 °C | — |

### Consumo medido (release, `atalaya-bench`)

La GPU estaba activa (`runtime_status = active`) durante toda la medición.

| Modo | CPU (% de un núcleo) | RAM (PSS) | Escrituras a disco | Presupuesto |
|---|---|---|---|---|
| Visible, 301 s | 0,51 % (0,13 % estilo Administrador de tareas) | 10,5 MB (máx. 10,6) | 0 bytes | < 2 % / < 80 MB / 0 |
| Compacto, 301 s | 0,16 % | 10,7 MB | 0 bytes | < 1 % / < 80 MB / 0 |
| Segundo plano, 120 s | 0,02 % | 10,6 MB | 0 bytes | mínimo |

Dentro del presupuesto en los tres modos. Frente a la Fase 2 (0,20 % visible), GPU y temperaturas suman unos 0,3 % de un núcleo. Coste de cada lectura en este equipo (200 lecturas con `pread`, descriptor abierto):

| Archivo | CPU por lectura | Tiempo de reloj | Nota |
|---|---|---|---|
| `gpu_busy_percent`, `mem_info_*`, `runtime_status` | 1–7 µs | igual | despreciable |
| `amdgpu` temp/freq, `k10temp` | 3–4 µs | igual | despreciable |
| `hp` `fan1_input`, `fan2_input` | **~1 ms cada uno** | ~1 ms | el kernel consulta el controlador embebido por ACPI |
| `acpitz` `temp1_input` | 0,2 ms | 0,5 ms | método ACPI |
| `nvme` `temp1/temp2_input` | 0,09 ms | **~4,6 ms cada uno** | comando SMART al disco; bloquea el hilo pero casi no usa CPU |

La fuente térmica cuesta unos 2,5 ms de CPU cada 2 s (≈ 0,12 % de un núcleo), casi todo en los ventiladores `hp`. El resto del aumento viene de la interfaz provisional, que ahora redibuja más texto cada segundo. El RAM bajó algo frente a la Fase 2 (10,5 frente a 11,4 MB): está dentro del ruido de una medición de PSS.

No hace falta corregir nada para cumplir el presupuesto. Si en la Fase 6 se busca margen, la mejora obvia es leer los sensores caros (ACPI, NVMe) con un intervalo propio más largo; está anotado como riesgo R16 en `ARQUITECTURA.md`.

## Pendiente
1. **Equipo con Windows 10 (NVIDIA + Intel UHD)**, todo sin probar:
   - `cargo run -p atalaya-sensors --example probe`: que aparezcan la NVIDIA (por NVML) y la Intel (por D3DKMT) sin duplicados, y contrastar uso, memoria, temperatura y frecuencia con el Administrador de tareas y con `nvidia-smi`.
   - Con LibreHardwareMonitor corriendo como administrador: temperatura de CPU, disco y ventiladores. Sin LHM: todo N/D, sin errores.
   - **Riesgo R15**: comprobar si consultar NVML o D3DKMT cada segundo impide que la NVIDIA entre en reposo (Optimus). Prueba: sin juegos abiertos, ver en el Administrador de tareas o en HWiNFO si la GPU dedicada pasa a reposo con Atalaya abierto y cerrado. Si la despierta, hay que detectar el estado de energía antes de leerla, como en Linux.
   - Medir con `scripts/measure.ps1` en los tres modos. Con LHM, medir también el CPU de LHM con y sin Atalaya (la consulta WMI se cobra en su proceso).
2. **Linux con NVIDIA o Intel**: el código existe y está probado con un sysfs falso, pero ningún equipo disponible lo ejecuta de verdad (el equipo con Windows 10 solo lleva Windows).
3. Ventiladores de placa en sobremesa (`nct6775`, `it87`): sin equipo para probarlo.

## Hallazgo en Windows 10 (2026-12-09): LibreHardwareMonitor 0.9.6 no expone WMI
Se descargó LibreHardwareMonitor v0.9.6 (oficial, `LibreHardwareMonitor.zip`) y se abrió como administrador: **no existe el espacio de nombres `root\LibreHardwareMonitor`** y los binarios no contienen el proveedor WMI. `windows/thermal.rs` lee justo de ahí, así que con esa versión las temperaturas salen siempre «N/D». Sin probar: versiones antiguas (0.9.3 o anteriores) y la alternativa de leer los sensores por otro medio (su biblioteca `LibreHardwareMonitorLib` o su servidor web). Decisión pendiente del usuario.

### Con LibreHardwareMonitor 0.9.3 sí funciona (2026-12-09)
`LibreHardwareMonitor-net472.zip` v0.9.3, abierto como administrador: **expone `root\LibreHardwareMonitor`** (16 sensores de temperatura en este equipo). Atalaya muestra «CPU 65 °C» y la temperatura en el anillo de la CPU y de la GPU. **Cosmético:** el detalle de Temperaturas lista sensores sin nombre útil («Temperature 27 °C · Temperature 38 °C»). **Coste (W1):** Atalaya con LHM 0,38 % de un núcleo y 29 MB (sin LHM: 0,37 %); el proceso de LHM pasa de 1,20 % a 1,73 % de un núcleo mientras Atalaya lo consulta, es decir, unos 0,5 % extra que se cobran en LHM y no en Atalaya. Conclusión: usar la **0.9.3 (o anterior)** hasta que se cambie el método de lectura; documentarlo en la guía de instalación.

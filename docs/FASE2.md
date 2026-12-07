# Fase 2 — Métricas base (CPU, RAM, disco, red) con muestreo adaptativo

**Estado: implementada y medida en Windows 10 y en Fedora, dentro del presupuesto en ambos.**

## Qué hay
- `crates/core` (sin código de SO):
  - `Snapshot`: todos los valores son `Option`; `None` se muestra como "N/D". Los vectores por núcleo se dimensionan una vez en `probe()`.
  - `Source`: `probe()` (detecta, abre descriptores, dimensiona), `sample()` (escribe solo sus campos), `cost()`.
  - `Config` / `Mode`: intervalos por fuente y por modo (visible, compacto, segundo plano) con los valores de `ARQUITECTURA.md` §5.2. Cada fuente se puede desactivar; mínimo 500 ms.
  - `Scheduler`: lógica pura que decide qué fuentes vencen. Los intervalos se avanzan sobre una rejilla y se agrupan con 100 ms de tolerancia, así que las fuentes de igual intervalo comparten un solo despertar. Tras una suspensión larga toma una muestra, no una ráfaga.
  - `RateCalc` y `cpu_usage`: tasas con el tiempo real entre lecturas. Descartan la lectura si el contador retrocede o si pasaron más de 30 s.
  - `History`: 6 series de 300 puntos en `RingBuffer`, solo en memoria. Un valor N/D se guarda como `NaN`.
  - `Collector`: **un solo hilo**. Duerme hasta el próximo vencimiento o un comando; sin nada activo duerme sin plazo.
- `crates/sensors` (un adaptador por sistema):
  - `linux/`: `/proc/stat`, `/proc/meminfo`, `/proc/diskstats`, `/proc/net/dev` y `cpufreq` por sysfs, con descriptores abiertos una vez y `pread`. Solo discos físicos (se descartan `dm-*`, `md*`, `loop*`, `zram*`) e interfaces con `device` en sysfs (se descartan `lo`, `veth`, bridges, docker), para no duplicar tráfico.
  - `windows/`: `GetSystemTimes` y `NtQuerySystemInformation` (CPU total y por núcleo), `GlobalMemoryStatusEx` y `SystemPageFileInformation` (RAM y swap), `IOCTL_DISK_PERFORMANCE` por disco físico y `GetIfEntry2` por interfaz física. Sin WMI y sin procesos externos. No pide administrador.
  - `examples/probe.rs`: imprime lo que miden las fuentes en el sistema actual.
- `crates/app`: ventana provisional con las métricas en texto, solo para medir el conjunto. El panel real es la Fase 5. `--mode=compact|background` fuerza un modo para medir.

## Decisiones y desvíos respecto a la Fase 0
- **Frecuencia de CPU en Windows**: `CallNtPowerInformation` devuelve la frecuencia nominal (2304 MHz fijo en el i5-8300H, aunque el turbo llega a más de 3 GHz), así que no es un valor "actual" y no se usa. Se emplea PDH `\Processor Information(0,N)\% Processor Performance` × frecuencia base, con la consulta abierta una sola vez y un contador por núcleo, tal como estimaba la Fase 0 (riesgo R10). Medido: 3130–3410 MHz bajo carga. Si PDH falla, la frecuencia queda en N/D.
- **Disco y red en Windows sin PDH**: las APIs nativas bastan, así que el coste de PDH solo se paga en la frecuencia.
- **Espera del hilo**: `recv_timeout` sobre un canal estándar. El `eventfd`/`poll` y `WaitForMultipleObjects` de `ARQUITECTURA.md` §5.1 se necesitan cuando entre el ping (Fase 4), no antes.
- **Swap en Windows** es el uso real de los archivos de paginación, no el límite de confirmación (commit).

## Verificado en Windows 10 (Intel i5-8300H, 8 núcleos, 16 GB)
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo test --workspace`: limpios (36 tests: 27 en `core`, 9 en `sensors`).
- Código de Linux: `cargo clippy --target x86_64-unknown-linux-gnu` limpio.
- Valores contrastados con fuentes independientes del sistema: RAM total 16 273 MB (`Win32_OperatingSystem`), pagefile 2078/981 MB (`Win32_PageFileUsage`), CPU total dentro del rango del contador `% de tiempo de procesador`.

### Consumo medido (release, `scripts/measure.ps1`)

| Modo | CPU (% de un núcleo) | RAM (private WS) | Escrituras a disco | Presupuesto |
|---|---|---|---|---|
| Visible, 299 s | 0,16 % (0,02 % estilo Administrador de tareas) | 13,2 MB (máx. 13,3) | 0 bytes | < 2 % / < 80 MB / 0 |
| Compacto, 299 s | 0,05 % | 13,2 MB (máx. 13,3) | 0 bytes | < 1 % / < 80 MB / 0 |
| Segundo plano, 119 s | 0,00 % | 12,1 MB (máx. 13,3) | 0 bytes | mínimo |

Una primera medición de compacto de solo 119 s dio 0,34 %: es ruido de una ventana corta (0,4 s de CPU en total, con la resolución de 15,6 ms del contador de tiempo de proceso). Repetida a 299 s dio 0,05 %.

Para comparar, la ventana mínima de la Fase 1 daba 0,02 % y 8,5 MB: el recolector con las cinco fuentes y el historial cuesta unos 5 MB y menos de 0,15 % de un núcleo.

## Verificado en Fedora (AMD Ryzen 3 4300U, 4 núcleos, 7,3 GB, KDE Wayland)
- `cargo test --workspace`: 41 tests pasan (5 `bench`, 27 `core`, 9 `sensors`).
- `cargo run -p atalaya-sensors --example probe`: las 5 fuentes (CPU, núcleos, RAM, disco, red) quedan disponibles y entregan valores.
- RAM 4324 MB usados de 7283 frente a 4318 de 7282 que da `free -m` en el mismo momento; el swap difiere porque cambia entre lecturas.
- Filtros: de `/sys/block` se elige solo `nvme0n1` (se descarta `zram0`) y de `/sys/class/net` solo `wlo1` (se descarta `lo`).
- `scaling_cur_freq` se lee sin root (uid 1000).

### Consumo medido (release, `atalaya-bench`, árbol de 1 proceso)

| Modo | CPU (% de un núcleo) | RAM (PSS) | Escrituras a disco | Presupuesto |
|---|---|---|---|---|
| Visible, 301 s | 0,20 % (0,05 % estilo Administrador de tareas) | 11,4 MB (máx. 11,5) | 0 bytes | < 2 % / < 80 MB / 0 |
| Compacto, 301 s | 0,06 % | 11,3 MB (máx. 11,4) | 0 bytes | < 1 % / < 80 MB / 0 |
| Segundo plano, 120 s | 0,03 % | 11,4 MB (máx. 11,4) | 0 bytes | mínimo |

La duración medida coincide con la nominal, así que no hubo suspensión durante las pruebas. La ventana mínima de la Fase 1 daba 0,09 % y 10,2 MB en Fedora: el recolector con las cinco fuentes cuesta poco más de 1 MB y unos 0,1 % de un núcleo.

## Pendiente
1. Comprobar con una unidad extraíble o un disco secundario que el filtro de discos no oculta dispositivos reales (aquí solo hay un NVMe).
2. Las temperaturas, la GPU y el ping llegan en las Fases 3 y 4.

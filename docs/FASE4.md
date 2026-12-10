# Fase 4 — Ping y FPS

**Estado: implementada en Linux y Windows. Verificada y medida en Fedora. Pendiente: probar el ping de Windows y PresentMon en el equipo con Windows 10.**

## Qué hay

### `crates/core`
- Fuentes nuevas:
  - `Ping`: cada 5 s en modo visible y en compacto; apagado en segundo plano.
  - `AppFps`: 1 s visible, 5 s compacto.
  - `GameFps`: **desactivado por defecto**; solo en modo visible cuando se activa.
- `Config::ping_hosts`: destinos del ping (por defecto `1.1.1.1` y `8.8.8.8`), solo direcciones IP.
- `PingWindow`: últimos 60 envíos (5 min).
  - Latencia del último envío; N/D si se perdió, para no mostrar una latencia vieja.
  - Jitter: media de la diferencia entre respuestas consecutivas.
  - Pérdida en %. Una respuesta de más de 2 s cuenta como perdida.
- `FrameCounter`: contador de cuadros compartido entre la interfaz y el recolector.
- `Source::idle()`: el recolector avisa a una fuente cuando deja de consultarse (desactivada o sin intervalo en el modo actual) para que libere lo caro. Lo usa PresentMon para no dejar un proceso vivo en segundo plano.
- `Snapshot`: `ping` (por host) y `fps` (app, juego y nombre del juego). `History`: series de latencia y FPS del juego.

### Ping (`crates/sensors`)
- **Linux** (`linux/ping.rs`):
  - Sockets ICMP sin privilegios (`SOCK_DGRAM`), sin root ni `ping`.
  - Precisión sin despertares extra: el kernel sella cada respuesta al llegar (`SO_TIMESTAMPNS`), y la respuesta se lee en la muestra siguiente sin perder precisión. Esto reemplaza el `poll()` previsto en la Fase 0 (ver `ARQUITECTURA.md` §5.1).
  - Hallazgo al probarlo: el kernel activa los sellos de forma diferida. Un paquete que llega antes (solo pasa con loopback, en microsegundos) se sella al leerlo. Se detecta y esa respuesta se descarta sin contarla como pérdida.
  - Lo enviado antes de una suspensión del equipo no cuenta como pérdida.
- **Windows** (`windows/ping.rs`, **sin probar**):
  - `IcmpSendEcho2` asíncrono con un evento, sin administrador.
  - La respuesta se recoge en la muestra siguiente con `WaitForSingleObject(…, 0)`.
  - Resolución de 1 ms (la del sistema).
  - Al cerrar, espera a que termine un envío en vuelo antes de liberar su búfer.

### FPS propios
- El renderizador por software de Slint no avisa de cada cuadro. Cada cuadro que dibuja responde a un `RedrawRequested` de winit, y se cuentan ahí (`slint::winit_030`, una API marcada como inestable: riesgo R18).
- Como la interfaz solo redibuja cuando cambia un dato, el valor esperado es ~1 FPS en modo visible.

### FPS de juegos (módulo opcional)
- Desactivado por defecto. Hasta que exista la configuración en la interfaz (Fase 5), se activa con `atalaya --game-fps`.
- **Linux, MangoHud** (`linux/mangohud.rs`):
  - Lee el CSV que MangoHud escribe en `$XDG_RUNTIME_DIR/atalaya-mangohud` (tmpfs: memoria, no disco). Atalaya no lanza nada.
  - Sigue el registro más reciente que crece y lo suelta cuando deja de crecer 3 s (juego cerrado).
  - Configuración que necesita MangoHud (la imprime `cargo run -p atalaya-sensors --example probe`):
    ```bash
    MANGOHUD_CONFIG="autostart_log=1,log_interval=500,output_folder=/run/user/1000/atalaya-mangohud" mangohud <juego>
    ```
    En Steam: `MANGOHUD_CONFIG="…" mangohud %command%` en las opciones de lanzamiento.
- **Windows, PresentMon** (`windows/presentmon.rs`, **sin probar**):
  - Lanza **un** PresentMon 2.x (`--output_stdout --v1_metrics`) mientras el módulo está activo, y lo detiene al pasar a compacto, a segundo plano o al desactivarlo.
  - Lee su CSV por un pipe de 1 MB sin bloquear.
  - Muestra el proceso en primer plano o, si no presenta cuadros (por ejemplo, el usuario mira Atalaya), el que más presentó, excluyendo `dwm.exe` y `explorer.exe`.
  - Al detenerlo, pide a PresentMon que cierre su sesión ETW, que si no sobreviviría al proceso.
- `fps_parse.rs`: lectura incremental de ambos CSV, probada con un registro real de MangoHud 0.8.2 (con los datos del equipo reemplazados por genéricos).

### Límites (explicados antes de construir, regla técnica 4)
- No hay API universal para los FPS de otro programa.
- **MangoHud:**
  - El juego tiene que lanzarse con MangoHud.
  - MangoHud se inyecta en el juego; no se garantiza cómo reaccione un anticheat.
- **PresentMon:**
  - Requiere el grupo "Performance Log Users". **Desde la Fase 8, Atalaya no lo usa si se ejecuta como administrador** (riesgo de elevación: ver `docs/FASE8.md`).
  - Hay que copiar el ejecutable junto a Atalaya (se podrá empaquetar en la Fase 7).
  - Gasta CPU propia, fuera del presupuesto de Atalaya.
- **En los dos casos:** el valor es la media de cada intervalo de 1 s, sin percentiles.

## Verificado en Fedora (Ryzen 3 4300U, Wi-Fi, KDE Wayland)
- `cargo clippy --workspace --all-targets -- -D warnings` limpio en Linux y con `--target x86_64-pc-windows-msvc`.
- `cargo test --workspace`: 82 tests (38 `core`, 39 `sensors`, 5 `bench`). Entre ellos:
  - Ping real a `127.0.0.1` y a `::1` (IPv6: 0,14 ms, 0 % de pérdida).
  - `192.0.2.1` sin respuesta → 100 % de pérdida.
  - Una hora de suspensión no cuenta como pérdida.
  - Una respuesta sellada al leer se descarta, no se cuenta.
  - MangoHud: un registro que crece, con nombre del juego, y que se suelta al detenerse.
  - PresentMon: preferencia por el proceso en primer plano y exclusión de `dwm.exe`.
  - `idle()` se llama al pasar a segundo plano y al desactivar la fuente.
- **Ping real** contra `1.1.1.1` y `8.8.8.8`, contrastado con `ping` del sistema al mismo tiempo: latencias en el mismo rango (80–2000 ms), 0 % de pérdida.
  - Las latencias son altas e irregulares porque el Wi-Fi tiene el ahorro de energía activo (`iw … get power_save` → `on`).
  - Las respuestas de ambos hosts llegan en la misma ráfaga, con 1–2 µs de diferencia. Por eso la latencia sale casi igual para los dos: es real, no un error de asignación (comprobado con los sellos crudos por host y secuencia). Riesgo R17.
- **FPS de juego real**: `vkcube` bajo MangoHud 0.8.2 con la configuración de arriba. Atalaya leyó 58–61 FPS en vivo con el nombre "vkcube" (la pantalla va a 60 Hz). Se comprobó antes que MangoHud 0.8.2 escribe el registro en vivo (~1 KB/s con `log_interval=100`), no solo al terminar.

### Consumo medido (release, `atalaya-bench`)

Con ping activo a los dos hosts. La duración medida coincide con la nominal (sin suspensiones).

| Escenario | CPU (% de un núcleo) | RAM (PSS) | Escrituras a disco | Presupuesto |
|---|---|---|---|---|
| Visible, 301 s | 0,55 % (0,14 % estilo Administrador de tareas) | 10,7 MB | 0 bytes | < 2 % / < 80 MB / 0 |
| Compacto, 301 s | 0,16 % | 10,7 MB | 0 bytes | < 1 % / < 80 MB / 0 |
| Segundo plano, 120 s | 0,02 % | 10,6 MB | 0 bytes | mínimo |
| Visible + `--game-fps` con `vkcube` bajo MangoHud, 121 s | 0,48 % | 10,8 MB | 0 bytes | < 2 % / < 80 MB / 0 |

Dentro del presupuesto en todos los escenarios.
- Frente a la Fase 3 (0,51 % visible), el ping y los FPS propios añaden unos 0,04 %.
- Leer el registro de MangoHud no se nota: 0,48 % con el módulo activo, dentro del ruido de una ventana de 2 minutos.
- En Linux el módulo de FPS no lanza procesos, así que no hay coste externo que sumar.
- El registro de MangoHud lo escribe MangoHud en tmpfs, no Atalaya: `write_bytes` de Atalaya sigue en 0.

## Pendiente
1. **Equipo con Windows 10**, todo sin probar:
   - Ping: contrastar con `ping.exe`; probar una IP que no responde (pérdida 100 %) y desconectar la red.
   - PresentMon 2.x: con un juego, con y sin permisos de ETW. Confirmar que los argumentos (`--v1_metrics`, `--no_console_stats`, `--terminate_existing_session`) existen en la versión usada, y que no quedan procesos ni sesiones ETW al cerrar Atalaya (`logman query -ets`).
   - Medir Atalaya con `--game-fps` y, aparte, la CPU del propio PresentMon.
   - FPS propios en Windows: que el contador de `RedrawRequested` dé ~1 FPS en reposo.
2. Ping IPv6 a un host remoto: en Linux se probó con `::1`; en Windows no se ha probado.

## Prueba de PresentMon en Windows 10 (2026-12-09)
Con PresentMon 2.6.1 (oficial, `PresentMon-2.6.1-x64.exe`): los argumentos que usa Atalaya (`--output_stdout`, `--no_console_stats`, `--v1_metrics`, `--session_name`, `--stop_existing_session`, y `--terminate_existing_session` al cerrar) **existen y se aceptan**. Sin elevación y sin pertenecer al grupo «Performance Log Users» falla con `access denied` al iniciar la sesión ETW, como documenta la Fase 8; no quedaron sesiones ETW. **Sin probar:** capturar FPS de un juego y medir el coste propio de PresentMon (requiere añadir al usuario a ese grupo).

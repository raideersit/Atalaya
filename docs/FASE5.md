# Fase 5 — Interfaz del panel

**Estado: implementada y verificada en Fedora (KDE Plasma, Wayland). Pendiente: probar la interfaz en el equipo con Windows 10 (detección de ventana oculta, tema del sistema, autodiagnóstico).**

## Qué hay

### Panel (`crates/app/ui/main.slint`)
- Tarjetas en dos columnas, una por widget activo, con valor, detalle y un gráfico en vivo de los últimos 5 minutos:
  - CPU (con temperatura, por núcleo y frecuencia), Memoria, GPU, Temperaturas y ventiladores, Disco, Red, Ping.
  - FPS de Atalaya, FPS de un juego (módulo opcional) y Autodiagnóstico (opcional).
- **Gráficos livianos**: un `Path` (equivale a un SVG simple) por serie, generado desde los búferes circulares. Disco y red llevan dos líneas con el mismo techo. Los techos se autoescalan a valores redondos (1, 2, 5 × 10^k) para que el eje no salte con cada muestra. Un valor N/D corta la línea: no se dibuja un valor inventado. Sin animaciones continuas.
- **Tema claro, oscuro o del sistema** (botón de la cabecera). El del sistema usa el color-scheme que informa Slint.
- **Widgets activables** (botón "Widgets"): un interruptor por widget. Apagar un widget apaga las fuentes que solo él usa: no se consultan. Se muestra qué hay apagado.
- **Modo compacto** (botón "Compacto" / "Expandir"): una ventana pequeña con una línea (CPU y su temperatura, RAM, GPU, ping). Solo consulta esas fuentes, cada 5 s. Disco, red, núcleos y FPS dejan de consultarse en este modo (cambio en `Config` respecto a la Fase 2; ver `ARQUITECTURA.md` §5.2).
- Un indicador de desplazamiento aparece cuando hay más tarjetas de las que caben (con todos los widgets son cinco filas).
- Un valor ausente se muestra como "N/D"; una GPU dedicada en reposo se muestra como "en reposo" y no se consulta.

### Pausa automática al ocultarse
Minimizada, tapada o en otro escritorio, la interfaz deja de recibir datos y no se repinta, y el recolector pasa a segundo plano (solo lo mínimo).
- **Hallazgo (riesgo R1), medido en KDE Plasma/Wayland:** al minimizar no llega `Occluded` ni `Resized`, solo `Focused(false)`. Pero el compositor deja de enviar cuadros a la ventana: 0 `RedrawRequested` en 10 s, frente a 1 por segundo.
- **Solución:** por cada actualización de datos, la interfaz pide un redibujo y arma un plazo de 3 s. Si el cuadro no llega, la ventana se da por oculta y el recolector pasa a segundo plano. Cualquier cuadro posterior (por ejemplo, al restaurarla) la reactiva al instante. Pausar al perder el foco no sirve: un panel de monitoreo se usa justo al lado de otra ventana.
- Se mantienen también `Occluded` y `is_minimized()` para Windows y otros entornos.
- Medido minimizando de verdad con un script de KWin: modo **Background 4 s después** de minimizar y **Visible al instante** al restaurar, sin un solo cuadro mientras estuvo oculta.

### Preferencias (`crates/core/src/settings.rs`, `crates/app/src/store.rs`)
- Archivo TOML en `~/.config/atalaya/config.toml` (Linux) o `%APPDATA%\\atalaya\\config.toml` (Windows). **Solo se escribe cuando el usuario cambia algo** (tema, un widget, el modo compacto), en un archivo temporal que se renombra. El uso normal no toca el disco.
- Lector propio y tolerante, sin la crate `toml`: ignora lo que no entiende, así un archivo editado a mano o de otra versión nunca impide arrancar.
- Los hosts del ping se editan en el archivo (`ping_hosts = ["1.1.1.1", "8.8.8.8"]`, máximo 8, solo direcciones IP). No hay editor en la interfaz todavía.
- `--config RUTA` usa otro archivo sin tocar el del usuario (pruebas y mediciones). Otras opciones: `--mode=compact|background` y `--settings` (abre el panel de widgets al arrancar).

### Autodiagnóstico (regla técnica 7)
Fuente `SelfStat` y widget "Autodiagnóstico de Atalaya", desactivado por defecto porque medirse tiene un coste (en Linux, leer `smaps_rollup` recorre las páginas del proceso). Muestra la CPU de Atalaya en % de un núcleo y su RAM con la misma definición del presupuesto: **PSS** en Linux (`/proc/self/smaps_rollup`) y *private working set* en Windows (`GetProcessMemoryInfo`).

### Otros cambios
- `Collector::start` ahora entrega a la interfaz el `State` completo (con el historial) y mantiene el candado durante la llamada, que debe ser barata. Antes solo recibía el `Snapshot`.
- `Source::idle()` se sigue llamando cuando una fuente deja de consultarse.
- Nuevos módulos del núcleo: `settings`, `graph` (generación de los comandos del `Path`).
- Nuevos módulos de la app: `view` (textos y gráficos de cada tarjeta, sin dependencia de Slint) y `store`.

## Verificado en Fedora (Ryzen 3 4300U, KDE Plasma, Wayland)
- `cargo fmt --check` y `cargo clippy --workspace --all-targets -- -D warnings`: limpios en Linux y con `--target x86_64-pc-windows-msvc`.
- `cargo test --workspace`: 111 tests (53 `core`, 42 `sensors`, 11 `app`, 5 `bench`). Los de la interfaz usan el backend de pruebas de Slint:
  - Los botones: un widget (máscara compartida, interruptor y archivo), el tema (se guarda), el modo compacto (tamaño, modo y archivo).
  - La detección de ventana oculta: por aviso del sistema, por cuadro que no llega y reactivación con un cuadro.
- **Capturas reales** de la ventana con `spectacle`: tema oscuro (sistema), tema claro con los gráficos llenándose, vista compacta y panel de widgets.
- **Dos errores encontrados al mirar las capturas y corregidos**:
  1. Los gráficos salían como un trazo corto y centrado: `Path` usa por defecto `fit: contain` (escala uniforme). Con `fit: fill` ocupan todo el ancho.
  2. En la vista compacta la línea se cortaba y el ping desaparecía; se ensanchó la ventana.
- **Autodiagnóstico contrastado con el banco externo.** La primera versión mostraba **0,00 %** de CPU frente a los 0,15 % del banco: el tiempo de CPU de un proceso avanza de a 10 ms (Linux) y, a 2 s por muestra, casi toda lectura vale 0. Se corrigió promediando las últimas 10 lecturas (~20 s, `WindowedRate`): ahora la tarjeta marca 0,11 % frente a 0,17 % del banco en 60 s, y la RAM 12 MB frente a 11,8 MB. El valor del widget es un promedio de unos 20 s, no instantáneo.
- **Ping con pérdida 7 %** en la ventana mientras el `ping` del sistema mostraba 0 %: comprobado que no es un error. El Wi-Fi de esta máquina tiene el ahorro de energía activo y da latencias de 50 ms a 1,8 s con el `ping` del sistema a cualquier ritmo; Atalaya cuenta como perdido lo que tarda más de 2 s (riesgo R17).

### Consumo medido (release, `atalaya-bench`)

| Escenario | CPU (% de un núcleo) | RAM (PSS) | Escrituras a disco | Presupuesto |
|---|---|---|---|---|
| Visible, widgets por defecto (8 tarjetas), 120 s, dos corridas | 0,82 % y 0,81 % (0,21 % estilo Administrador de tareas) | 12,0 y 12,2 MB | 0 bytes | < 2 % / < 80 MB / 0 |
| Compacto, 301 s | 0,13 % | 10,3 MB | 0 bytes | < 1 % / < 80 MB / 0 |
| Oculta (minimizada con KWin), 120 s | 0,02 % | 11,9 MB | 0 bytes | mínimo |
| Visible con los 10 widgets, MangoHud y `vkcube` activos, 121 s | 0,74 % | 12,1 MB (máx. 12,4) | 0 bytes | < 2 % / < 80 MB / 0 |

Dentro del presupuesto en todos los escenarios.
- **Una primera medición del escenario visible dio 0,97 %.** Se repitió dos veces con la máquina en reposo y dio 0,81–0,82 %: la primera se inflaba porque durante ella se ejecutaban otros comandos. Las cifras de la tabla son las de las corridas limpias.
- Frente a la Fase 4 (0,55 % visible), el panel real cuesta unos 0,27 % más de un núcleo: dibujar ocho tarjetas con texto y gráficos cada segundo. Sigue a menos de la mitad del límite. La optimización queda para la Fase 6 (por ejemplo, no regenerar los gráficos de una serie que no cambió y reducir los puntos del `Path`).
- La RAM sube ~1,5 MB frente a la Fase 4 (10,7 → 12,2 MB): fuentes, texto y los `Path`.
- Con la ventana oculta la CPU baja a 0,02 % y no hay cuadros: la detección de ventana oculta funciona también bajo medición, no solo en el registro de eventos.
- Ningún escenario escribió a disco. El archivo de preferencias solo se escribe cuando el usuario cambia algo, y el registro de MangoHud lo escribe MangoHud en tmpfs, no Atalaya.

## Pendiente
1. **Equipo con Windows 10**, todo sin probar:
   - La detección de ventana oculta: minimizar, tapar con otra ventana y restaurar. Allí debería actuar `Occluded`/`is_minimized()`; el plazo de 3 s queda de respaldo. Verificar con `ATALAYA_DEBUG_EVENTS=1`, que imprime los eventos de ventana y los cambios de modo.
   - El tema del sistema (claro/oscuro) y el aspecto de las fuentes.
   - El autodiagnóstico: contrastar la RAM con el *private working set* del Administrador de tareas y la CPU con `measure.ps1`.
2. **Bandeja del sistema**: no se implementó (riesgo R22). Slint 1.19 trae un `SystemTrayIcon` propio que conviene evaluar antes que `ksni` + `tray-icon`, midiendo su coste.
3. Editor de hosts del ping en la interfaz, y reordenar o redimensionar tarjetas: fuera de esta fase.
4. Un cambio de tema con el sistema (de claro a oscuro con la ventana abierta) no se probó.

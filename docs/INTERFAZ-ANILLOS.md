# Interfaz con anillos

**Estado: implementada y verificada en Fedora. Las dos fuentes nuevas de Windows solo compilan y pasan clippy (sin probar en hardware).**

Pedida por el usuario a partir de una captura de otro monitor: una vista más cómoda, con anillos para los porcentajes, barras para los discos y datos de red más completos.

## Qué cambió
- **Vista de anillos** (nueva y por defecto): CPU y GPU con un anillo cada una; Memoria con dos (RAM e Intercambio, el segundo solo si hay swap); el porcentaje o el valor en el centro y la temperatura debajo. Un anillo pasa a rojo a partir del 90 %.
- **Discos con barras de espacio usado** (nuevo dato): hasta 3 discos o particiones, y «+N más» si hay más; debajo, la velocidad de lectura y escritura.
- **Red con nombre de la interfaz y direcciones IPv4 e IPv6** (nuevo dato).
- **Interruptores en «Widgets → Aspecto»:** anillos o gráficos del historial, y mostrar u ocultar las direcciones IP (conviene ocultarlas al compartir capturas). Ambos se guardan en `config.toml` (`view = "rings"|"graphs"`, `show_ips`).
- La **vista de gráficos** se conserva tal cual, y ahora también muestra el nombre de la red, las IP y el espacio de los discos.

## Datos nuevos (dos fuentes, cada 10 s)
| Fuente | Linux | Windows |
|---|---|---|
| `DiskSpace` | `/proc/self/mountinfo` + `statvfs`; solo sistemas de archivos reales, un montaje por dispositivo (los subvolúmenes de btrfs no se repiten); como `df`, el total descuenta el espacio reservado | unidades fijas con `GetDiskFreeSpaceExW` (sin red, CD ni extraíbles) |
| `NetInfo` | `getifaddrs`: primera interfaz física activa con IPv4 (la IPv6 global si existe, si no la de enlace local) | `GetAdaptersAddresses`: Ethernet y Wi-Fi activos |

La elección de la interfaz (`netpick.rs`) es lógica pura compartida por los dos sistemas. Ambas fuentes se encienden con los widgets Disco y Red, no se consultan en modo compacto y se apagan con el widget.

## Verificado
- **135 tests** (antes 115); clippy limpio en Linux y con `--target x86_64-pc-windows-msvc`.
- **Contra el sistema:** el espacio de `/` coincide con `df` (94,8 GiB usados) y la interfaz, IPv4 e IPv6 coinciden exactamente con `ip addr`. Aparece además `/boot`, que `df` no listó porque no se le pidió.
- **Capturas de la propia ventana** con la nueva opción `--snapshot=SEGUNDOS:RUTA.ppm` (usa `Window::take_snapshot` de Slint, no la pantalla): vista de anillos en oscuro, vista de gráficos en claro y el panel de Widgets. Dos defectos hallados y corregidos al mirarlas: la barra de espacio salía centrada (en Slint un elemento sin `x` se centra solo) y el detalle de la CPU tocaba el anillo.
- **Consumo** (`atalaya-bench`, Fedora, release, 0 escrituras a disco):

| Vista | CPU (% de un núcleo) | RAM (PSS) |
|---|---|---|
| Anillos, 8 widgets | **0,57 % y 0,60 %** (dos corridas de 120 s) | 11,5–11,6 MB |
| Gráficos, 8 widgets | 0,68 % | 11,6 MB |
| Compacto | 0,12 % | 9,5 MB |

Los anillos no encarecen: cuestan algo menos que los gráficos (menos texto de ruta que analizar). Las dos fuentes nuevas se leen cada 10 s y cuestan microsegundos.

## Lección de proceso
Dos veces, al intentar capturar la pantalla con `spectacle -a`, salió la **ventana activa del usuario** (primero su navegador y luego un documento) en vez de Atalaya, porque KWin no deja a una app robar el foco. Las dos imágenes se borraron al instante. Por eso existe `--snapshot`: la imagen sale de la propia app y no puede incluir otra ventana.

## Pendiente
1. **Equipo con Windows:** probar `DiskSpace` y `NetInfo` (unidades fijas, nombre del adaptador, IPs) y mirar el aspecto de los anillos.
2. La vista de anillos mantiene el gráfico en Temperaturas y Ping (no tienen anillo natural). Si se prefiere sin gráficos en esa vista, es un cambio pequeño.
3. Con más de 3 discos solo se muestran 3 y un resumen; no hay desplazamiento dentro de la tarjeta.

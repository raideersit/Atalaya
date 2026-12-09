# Fase 8 — Revisión final (seguridad, consumo y consistencia entre sistemas)

**Estado: revisada en Fedora con Opus 5.5 (effort high). 5 hallazgos corregidos, 3 aceptados con motivo y 3 pendientes del equipo con Windows.**

## Cómo se revisó
- **Inventario de riesgo:** ~8 400 líneas de Rust. El código `unsafe` está concentrado en los adaptadores de Windows (GPU, ping, frecuencia, red, memoria, disco) y en el ping de Linux; solo hay un `expect` fuera de los tests (seguro: se comprueba justo antes).
- **Lectura dirigida** de lo que recibe datos de fuera (sysfs, `/proc`, CSV de MangoHud y PresentMon, `pci.ids`, el archivo de preferencias), lo que lanza procesos (PresentMon), lo que escribe en disco (preferencias) y lo que descarga la CI.
- **Dependencias:** las 546 crates de `Cargo.lock` consultadas contra la base pública de vulnerabilidades OSV (RustSec).
- **Cada sospecha se reprodujo antes de darla por buena** (por ejemplo, el pánico de MangoHud con un programa de prueba).

## Hallazgos, de más a menos grave

| # | Gravedad | Hallazgo | Estado |
|---|---|---|---|
| S1 | **Alta** (Windows) | **Elevación de privilegios con PresentMon.** Las instrucciones pedían ejecutar Atalaya como administrador para usar PresentMon, y el ejecutable se busca en la carpeta de Atalaya, que el instalador pone en `%LOCALAPPDATA%` y que cualquier programa del usuario puede modificar. Un programa sin privilegios podía dejar ahí un `PresentMon*.exe` falso y conseguir permisos de administrador cuando el usuario abriera Atalaya elevada. | **Corregido.** Con Atalaya elevada el módulo no lanza PresentMon (`is_elevated()` con el token del proceso; si no se puede saber, se asume elevada). El camino es el grupo "Performance Log Users". Pistas y documentación actualizadas. Sin probar en Windows. |
| S2 | **Alta** (cadena de suministro) | **La CI descargaba y ejecutaba herramientas sin versión fija:** `appimagetool` de la rama "continuous" (cambia sin aviso), `cargo-generate-rpm` sin versión y NSIS sin versión. Si alguna se comprometiera, los paquetes publicados llevarían código ajeno. | **Corregido.** `appimagetool` 1.9.1 con su huella SHA-256 verificada (`ed4ce84f…`, la que publica GitHub para ese archivo); `cargo-generate-rpm` 0.21.1; NSIS 3.13.0. |
| R1 | **Media** (robustez) | **Pánico con un archivo de nombre raro en la carpeta de MangoHud.** `mangohud_game_name` cortaba el nombre por bytes con `split_at`; un archivo como `ñabcdefghijklmnopqrs.csv` hacía caer el corte en medio de la «ñ». Como el perfil release aborta ante cualquier pánico, **Atalaya se cerraba**. Reproducido con un programa de prueba. | **Corregido** comprobando el límite de carácter; tests con «Ñandú», «ñ…» y «ááá…». |
| D1 | **Media** (dependencias) | **`serde_json` 1.0.156** tenía dos vulnerabilidades (RUSTSEC-2026-0649 y -0650: validación omitida en `RawValue` y desbordamiento de pila con entrada no confiable). Llega a través de Slint. Atalaya no lee JSON externo, así que el riesgo práctico era bajo. | **Corregido:** actualizado a 1.0.157. |
| C1 | **Baja** (consistencia) | **La versión mínima de Rust declarada era 1.80**, pero Slint 1.19 exige 1.95: quien compilara con un Rust entre 1.80 y 1.94 recibía errores confusos. | **Corregido:** `rust-version = "1.95"`; con ello, `map_or(true, …)` pasa a `is_none_or(…)` (6 sitios). |
| D2 | Baja (dependencias) | **7 crates marcadas "sin mantenimiento"** en RustSec: `bincode`, `chrono`, `pin-utils`, `ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive`. No son vulnerabilidades. Todas llegan a través de Slint y winit. | **Aceptado:** no hay nada que cambiar de nuestro lado; se resolverá cuando Slint las sustituya. Repetir la consulta en cada versión. |
| A1 | Baja | **`panic = "abort"`:** cualquier pánico cierra la app entera en lugar de dejar un hilo muerto y la interfaz congelada. | **Aceptado:** es preferible a una interfaz que muestra datos viejos como si fueran actuales. La revisión no encontró otros pánicos alcanzables. |
| A2 | Baja | **Binarios e instalador sin firmar** (Windows SmartScreen avisará de «editor desconocido»; el RPM no lleva firma GPG). | **Aceptado** por ahora: firmar requiere un certificado de pago o una clave GPG publicada. |
| W1 | Pendiente (Windows) | **Coste de las temperaturas en Windows:** LibreHardwareMonitor por WMI está marcado como caro y se consulta cada 2 s, sin la lectura espaciada que tienen los sensores lentos en Linux. No se pudo medir. | Medir con `scripts\profile.ps1`; si cuesta más de ~0,1 %, aplicar un intervalo más largo. |
| W2 | Pendiente (Windows) | **Todo el código `unsafe` de Windows** (D3DKMT, IcmpSendEcho2, PresentMon, token del proceso) solo se ha compilado y pasado por clippy; nunca se ejecutó. | Probar en el equipo con Windows (`docs/PRUEBAS-MANUALES.md`). |
| W3 | Pendiente (Windows) | **Detección de ventana oculta en Windows** (`Occluded`/`is_minimized` y el plazo de 3 s) sin probar. | Igual que W2. |

## Revisado y sin problemas
- **Entradas externas:** la lectura de `/proc`, sysfs, `pci.ids`, el archivo de preferencias y los CSV usa búferes acotados, `get()` en lugar de índices, y descarta lo que no entiende. Ningún dato de fuera puede hacer crecer la memoria sin límite (los CSV leen como mucho 16 trozos por muestra y una línea incompleta se corta a 64 KB).
- **Escrituras a disco:** solo el archivo de preferencias, al cambiar algo, en un temporal que se renombra.
- **Carpeta de MangoHud:** vive en `$XDG_RUNTIME_DIR` (tmpfs, solo del usuario), así que otros usuarios no pueden dejar archivos ahí.
- **Ping:** solo envía a las IP configuradas; las respuestas se validan (tipo, código, longitud) y se leen como mucho 64 por muestra.
- **Consumo:** sin cambios en esta fase (los arreglos no tocan el camino caliente). Cifras de referencia en `docs/FASE6.md`.
- **Consistencia Linux / Windows:** las 11 fuentes existen en ambos sistemas con la misma interfaz; las diferencias están documentadas (RAM como PSS frente a *private working set*, resolución del ping de µs frente a 1 ms).

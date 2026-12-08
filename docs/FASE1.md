# Fase 1 — Esqueleto y banco de medición

**Estado: completada. Slint medido en Fedora y Windows 10, dentro del presupuesto en ambos; CI en verde en Ubuntu y Windows. Pendiente no bloqueante: comparar con Tauri.**

## Qué hay
- `Cargo.toml`: workspace con perfil `release` orientado a tamaño (`opt-level = "s"`, LTO, `panic = "abort"`).
- `crates/core`: `RingBuffer<T, N>` de tamaño fijo, con 3 tests. Sin código de SO.
- `crates/app` (binario `atalaya`): ventana mínima de Slint con renderizador por software y una etiqueta que cambia 1 vez por segundo. Es el banco de medición de `ARQUITECTURA.md` §2.3, no la interfaz final.
- `crates/bench` (`atalaya-bench`, solo Linux): mide CPU (% de un núcleo), RAM (PSS) y escrituras a disco de un PID y sus hijos, y devuelve código de salida 1 si pasa el presupuesto. Tiene 5 tests.
- `scripts/measure.sh` (Fedora) y `scripts/measure.ps1` (Windows, **sin probar todavía**).
- `.github/workflows/ci.yml`: fmt, clippy con `-D warnings`, tests y build release en Ubuntu y Windows. **Ejecutado y en verde** en `ubuntu-latest` y `windows-latest` (run 47728958340, rama `fase-0-arquitectura`).

## Comandos
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p atalaya                 # desarrollo
scripts/measure.sh target/release/atalaya 300   # mide 5 min contra el presupuesto
```

## Verificado (Fedora, KDE Wayland, Ryzen 3 4300U)
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo test --workspace` (8 tests): limpios.
- `atalaya-bench` detecta un `sleep` ocioso (0,00 %, 0,3 MB) y un bucle ocupado (99,75 %, falla con código 1).
- **Medición de la ventana mínima de Slint** (release, renderizador por software, 1 actualización/s, 301 s, 1 proceso):

| | Medido | Presupuesto | Criterio de corte de Fase 1 |
|---|---|---|---|
| CPU (% de un núcleo) | 0,09 % (0,02 % estilo Administrador de tareas) | < 2 % | 0,3 % |
| RAM (PSS) | 10,2 MB promedio y máximo | < 80 MB | 40 MB |
| Escrituras a disco | 0 bytes | 0 | — |

Es una ventana con una etiqueta, no el panel real: sirve para confirmar que el stack deja margen. La estimación de la Fase 0 (12–30 MB) resultó algo pesimista. Los números reales del panel se miden en la Fase 6.

## Pendiente
1. Medir Tauri para comparar (requiere `webkit2gtk4.1-devel` y herramientas de Tauri; no instalado). No bloquea: Slint ya cumple el criterio.
2. ~~Verificar en Windows 10~~ Hecho (299 s, 197 muestras, Windows 10 en español, 8 núcleos): CPU 0,02 % de un núcleo, RAM 8,5 MB promedio y 8,7 MB máximo (private working set), 0 bytes escritos a disco (contador `WriteTransferCount`, ahora integrado en `measure.ps1`). Todo dentro del presupuesto. El script se corrigió para leer la RAM por WMI y PID (el contador `Get-Counter` en inglés devolvía 0 en Windows en español).
3. Comprobar si KDE/Wayland avisa cuando la ventana se minimiza (riesgo R1).
4. Instalar `sysstat` y `perf` en Fedora si se quiere contrastar `atalaya-bench` con `pidstat`.

# Fase 1 — Esqueleto y banco de medición

**Estado: Slint medido en Fedora y dentro del presupuesto. Pendiente: Windows 10, CI en GitHub y comparación con Tauri.**

## Qué hay
- `Cargo.toml`: workspace con perfil `release` orientado a tamaño (`opt-level = "s"`, LTO, `panic = "abort"`).
- `crates/core`: `RingBuffer<T, N>` de tamaño fijo, con 3 tests. Sin código de SO.
- `crates/app` (binario `perfdash`): ventana mínima de Slint con renderizador por software y una etiqueta que cambia 1 vez por segundo. Es el banco de medición de `ARQUITECTURA.md` §2.3, no la interfaz final.
- `crates/bench` (`perfdash-bench`, solo Linux): mide CPU (% de un núcleo), RAM (PSS) y escrituras a disco de un PID y sus hijos, y devuelve código de salida 1 si pasa el presupuesto. Tiene 5 tests.
- `scripts/measure.sh` (Fedora) y `scripts/measure.ps1` (Windows, **sin probar todavía**).
- `.github/workflows/ci.yml`: fmt, clippy con `-D warnings`, tests y build release en Ubuntu y Windows. **Aún no ejecutado**: depende de subir la rama a GitHub.

## Comandos
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p perfdash                 # desarrollo
scripts/measure.sh target/release/perfdash 300   # mide 5 min contra el presupuesto
```

## Verificado (Fedora, KDE Wayland, Ryzen 3 4300U)
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo test --workspace` (8 tests): limpios.
- `perfdash-bench` detecta un `sleep` ocioso (0,00 %, 0,3 MB) y un bucle ocupado (99,75 %, falla con código 1).
- **Medición de la ventana mínima de Slint** (release, renderizador por software, 1 actualización/s, 301 s, 1 proceso):

| | Medido | Presupuesto | Criterio de corte de Fase 1 |
|---|---|---|---|
| CPU (% de un núcleo) | 0,09 % (0,02 % estilo Administrador de tareas) | < 2 % | 0,3 % |
| RAM (PSS) | 10,2 MB promedio y máximo | < 80 MB | 40 MB |
| Escrituras a disco | 0 bytes | 0 | — |

Es una ventana con una etiqueta, no el panel real: sirve para confirmar que el stack deja margen. La estimación de la Fase 0 (12–30 MB) resultó algo pesimista. Los números reales del panel se miden en la Fase 6.

## Pendiente
1. Medir Tauri para comparar (requiere `webkit2gtk4.1-devel` y herramientas de Tauri; no instalado). No bloquea: Slint ya cumple el criterio.
2. Verificar en Windows 10: compilar, correr `measure.ps1` (sin probar) y medir el mismo banco.
3. Subir la rama a GitHub y comprobar que la CI pasa en Ubuntu y Windows (Ubuntu usa `libfontconfig1-dev`; en Windows no se ha probado la compilación de Slint).
4. Comprobar si KDE/Wayland avisa cuando la ventana se minimiza (riesgo R1).
5. Instalar `sysstat` y `perf` en Fedora si se quiere contrastar `perfdash-bench` con `pidstat`.

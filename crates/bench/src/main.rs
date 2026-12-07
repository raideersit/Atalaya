//! perfdash-bench: mide CPU, RAM y escrituras a disco de un PID y sus descendientes.
//!
//! Definiciones (docs/ARQUITECTURA.md §1):
//! - CPU: % de UN núcleo (100 % = un núcleo completo), promedio de la ventana.
//! - RAM: suma de PSS (`smaps_rollup`) de todo el árbol de procesos.
//! - Disco: diferencia de `write_bytes` de `/proc/PID/io`.
//!
//! En Windows se usa `scripts/measure.ps1`.

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
fn main() {
    std::process::exit(linux::run());
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("perfdash-bench solo está disponible en Linux. En Windows usa scripts/measure.ps1.");
    std::process::exit(2);
}

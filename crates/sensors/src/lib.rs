//! Adaptadores de sensores de Atalaya: uno por sistema operativo.
//!
//! La interfaz de usuario solo usa `atalaya-core`; el `#[cfg]` por sistema vive únicamente aquí
//! (docs/ARQUITECTURA.md §3). Ninguna fuente lanza procesos externos ni exige administrador.

use atalaya_core::Source;

#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(any(target_os = "linux", windows))]
mod nvml;
#[cfg(any(windows, test))]
mod win_math;
#[cfg(windows)]
mod windows;

/// Fuentes de métricas disponibles en el sistema actual. Cada una decide en `probe()` si
/// existe en este equipo.
pub fn default_sources() -> Vec<Box<dyn Source>> {
    #[cfg(target_os = "linux")]
    return linux::sources();
    #[cfg(windows)]
    return windows::sources();
    #[cfg(not(any(target_os = "linux", windows)))]
    return Vec::new();
}

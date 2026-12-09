//! Adaptadores de sensores de Atalaya: uno por sistema operativo.
//!
//! La interfaz de usuario solo usa `atalaya-core`; el `#[cfg]` por sistema vive únicamente aquí
//! (docs/ARQUITECTURA.md §3). Ninguna fuente lanza procesos externos ni exige administrador.

use atalaya_core::{Config, Source};

mod fps_parse;
mod icmp;
#[cfg(any(target_os = "linux", test))]
mod linux;
mod netpick;
#[cfg(any(target_os = "linux", windows))]
mod nvml;
#[cfg(any(windows, test))]
mod win_math;
#[cfg(windows)]
mod windows;

/// Fuentes de métricas disponibles en el sistema actual. Cada una decide en `probe()` si
/// existe en este equipo.
pub fn default_sources(config: &Config) -> Vec<Box<dyn Source>> {
    #[cfg(target_os = "linux")]
    return linux::sources(config);
    #[cfg(windows)]
    return windows::sources(config);
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = config;
        Vec::new()
    }
}

/// Qué tiene que hacer el usuario para que el módulo de FPS de juegos tenga datos.
pub fn game_fps_setup_hint() -> String {
    #[cfg(target_os = "linux")]
    return linux::setup_hint();
    #[cfg(windows)]
    return windows::setup_hint();
    #[cfg(not(any(target_os = "linux", windows)))]
    return String::from("No disponible en este sistema.");
}

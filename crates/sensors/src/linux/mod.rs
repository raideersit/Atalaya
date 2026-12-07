//! Adaptador de Linux: lee `/proc` y sysfs con descriptores que se abren una sola vez y se
//! releen con `pread` (sin reabrir, sin procesos externos, sin asignar por muestra).

pub mod parse;

#[cfg(target_os = "linux")]
mod sources;
#[cfg(target_os = "linux")]
pub use sources::sources;

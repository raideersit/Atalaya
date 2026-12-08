//! Adaptador de Linux: lee `/proc` y sysfs con descriptores que se abren una sola vez y se
//! releen con `pread` (sin reabrir, sin procesos externos, sin asignar por muestra).

pub mod parse;

#[cfg(target_os = "linux")]
mod gpu;
#[cfg(target_os = "linux")]
mod hwmon;
#[cfg(target_os = "linux")]
mod sources;
#[cfg(all(target_os = "linux", test))]
mod testfs;

#[cfg(target_os = "linux")]
pub fn sources() -> Vec<Box<dyn atalaya_core::Source>> {
    let mut v = sources::sources();
    v.push(Box::new(gpu::Gpus::new("/sys")));
    v.push(Box::new(hwmon::Thermal::new("/sys")));
    v
}

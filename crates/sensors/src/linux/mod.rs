//! Adaptador de Linux: lee `/proc` y sysfs con descriptores que se abren una sola vez y se
//! releen con `pread` (sin reabrir, sin procesos externos, sin asignar por muestra).

pub mod parse;

#[cfg(target_os = "linux")]
mod diskspace;
#[cfg(target_os = "linux")]
mod gpu;
#[cfg(target_os = "linux")]
mod hwmon;
#[cfg(target_os = "linux")]
mod mangohud;
#[cfg(target_os = "linux")]
mod netinfo;
#[cfg(target_os = "linux")]
mod ping;
#[cfg(target_os = "linux")]
pub use mangohud::setup_hint;
#[cfg(target_os = "linux")]
mod selfstat;
#[cfg(target_os = "linux")]
mod sources;
#[cfg(all(target_os = "linux", test))]
mod testfs;

#[cfg(target_os = "linux")]
pub fn sources(config: &atalaya_core::Config) -> Vec<Box<dyn atalaya_core::Source>> {
    let mut v = sources::sources();
    v.push(Box::new(gpu::Gpus::new("/sys")));
    v.push(Box::new(hwmon::Thermal::new("/sys")));
    v.push(Box::new(ping::Ping::new(&config.ping_hosts)));
    v.push(Box::new(mangohud::MangoHud::new(mangohud::log_dir())));
    v.push(Box::new(selfstat::SelfStat::new()));
    v.push(Box::new(diskspace::DiskSpaceSource::default()));
    v.push(Box::new(netinfo::NetInfoSource));
    v
}

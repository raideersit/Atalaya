//! Adaptador de Windows: APIs nativas, sin PDH, sin WMI y sin procesos externos.
//!
//! - CPU: `GetSystemTimes` (total) y `NtQuerySystemInformation` (por núcleo).
//! - Frecuencia: contador PDH `% Processor Performance` × frecuencia base (ver `freq.rs`).
//! - RAM y swap: `GlobalMemoryStatusEx` y `NtQuerySystemInformation(SystemPageFileInformation)`.
//! - Disco: `IOCTL_DISK_PERFORMANCE` sobre cada disco físico (no pide administrador).
//! - Red: `GetIfEntry2` sobre las interfaces físicas.
//! - GPU: NVML (NVIDIA) y D3DKMT (resto), ver `gpu.rs`.
//! - Temperaturas: LibreHardwareMonitor por WMI si está corriendo, ver `thermal.rs`.
//! - Ping: `IcmpSendEcho2` asíncrono, ver `ping.rs`.
//! - FPS de juegos (opcional, apagado): PresentMon, ver `presentmon.rs`.

mod cpu;
mod disk;
mod diskspace;
mod freq;
mod gpu;
mod memory;
mod net;
mod netinfo;
mod ping;
mod presentmon;
mod selfstat;
mod thermal;

pub use presentmon::setup_hint;

use atalaya_core::{Config, Source};

pub fn sources(config: &Config) -> Vec<Box<dyn Source>> {
    vec![
        Box::new(cpu::Cpu::default()),
        Box::new(cpu::CpuCores::default()),
        Box::new(memory::Memory::default()),
        Box::new(disk::Disk::default()),
        Box::new(net::Network::default()),
        Box::new(gpu::Gpus::default()),
        Box::new(thermal::Thermal::default()),
        Box::new(ping::Ping::new(&config.ping_hosts)),
        Box::new(presentmon::PresentMon::default()),
        Box::new(selfstat::SelfStat::default()),
        Box::new(diskspace::DiskSpaceSource),
        Box::new(netinfo::NetInfoSource),
    ]
}

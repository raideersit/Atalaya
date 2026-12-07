//! Adaptador de Windows: APIs nativas, sin PDH, sin WMI y sin procesos externos.
//!
//! - CPU: `GetSystemTimes` (total) y `NtQuerySystemInformation` (por núcleo).
//! - Frecuencia: contador PDH `% Processor Performance` × frecuencia base (ver `freq.rs`).
//! - RAM y swap: `GlobalMemoryStatusEx` y `NtQuerySystemInformation(SystemPageFileInformation)`.
//! - Disco: `IOCTL_DISK_PERFORMANCE` sobre cada disco físico (no pide administrador).
//! - Red: `GetIfEntry2` sobre las interfaces físicas.

mod cpu;
mod disk;
mod freq;
mod memory;
mod net;

use atalaya_core::Source;

pub fn sources() -> Vec<Box<dyn Source>> {
    vec![
        Box::new(cpu::Cpu::default()),
        Box::new(cpu::CpuCores::default()),
        Box::new(memory::Memory::default()),
        Box::new(disk::Disk::default()),
        Box::new(net::Network::default()),
    ]
}

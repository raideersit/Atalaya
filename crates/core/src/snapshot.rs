//! `Snapshot`: última lectura de todas las métricas (docs/ARQUITECTURA.md §4.1).
//!
//! Cada valor es un `Option`: `None` significa "N/D" (el sistema no lo expone o la fuente está
//! apagada). Nunca se rellena un valor inventado. Los vectores se dimensionan una sola vez al
//! detectar el hardware (`Source::probe`), así que muestrear no asigna memoria.

use crate::SourceId;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub cpu: Cpu,
    pub memory: Memory,
    pub disk: Disk,
    pub net: Net,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cpu {
    /// Uso total, 0–100 (% de la capacidad de todos los núcleos).
    pub usage: Option<f32>,
    /// Un elemento por núcleo lógico. Vacío hasta que `CpuCores` se detecta.
    pub cores: Vec<Core>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Core {
    /// Uso del núcleo, 0–100.
    pub usage: Option<f32>,
    /// Frecuencia actual en MHz, tal como la informa el sistema.
    pub freq_mhz: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Memory {
    pub total: Option<u64>,
    /// `total - available`.
    pub used: Option<u64>,
    pub available: Option<u64>,
    pub swap_total: Option<u64>,
    pub swap_used: Option<u64>,
}

/// Bytes por segundo, sumados sobre los discos físicos.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Disk {
    pub read_bps: Option<f64>,
    pub write_bps: Option<f64>,
}

/// Bytes por segundo, sumados sobre las interfaces físicas.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Net {
    pub down_bps: Option<f64>,
    pub up_bps: Option<f64>,
}

impl Snapshot {
    /// Vuelve a "N/D" los campos de una fuente (por ejemplo, al desactivarla).
    /// Conserva el tamaño del vector de núcleos para no reasignar.
    pub fn clear(&mut self, id: SourceId) {
        match id {
            SourceId::Cpu => self.cpu.usage = None,
            SourceId::CpuCores => {
                for c in &mut self.cpu.cores {
                    *c = Core::default();
                }
            }
            SourceId::Memory => self.memory = Memory::default(),
            SourceId::Disk => self.disk = Disk::default(),
            SourceId::Network => self.net = Net::default(),
        }
    }
}

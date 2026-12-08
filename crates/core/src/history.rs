//! Historial en memoria, en búferes circulares de tamaño fijo (docs/ARQUITECTURA.md §4.3).
//! Nunca se escribe a disco.

use crate::{RingBuffer, Snapshot, SourceId, SourceSet};

/// Puntos por serie: unos 5 minutos a 1 s.
pub const HISTORY_LEN: usize = 300;

pub type Series = RingBuffer<f32, HISTORY_LEN>;

/// Un punto por muestra tomada. Un valor N/D se guarda como `NaN` para conservar el eje de tiempo.
#[derive(Debug, Clone, Default)]
pub struct History {
    pub cpu: Series,
    /// RAM usada, % del total.
    pub memory: Series,
    pub disk_read: Series,
    pub disk_write: Series,
    pub net_down: Series,
    pub net_up: Series,
    /// Uso de la primera GPU, 0–100.
    pub gpu: Series,
    /// Temperatura de CPU, °C.
    pub cpu_temp: Series,
    /// Latencia del primer host de ping, ms. Un envío perdido se guarda como `NaN`.
    pub ping: Series,
    /// FPS del juego seguido (módulo opcional).
    pub game_fps: Series,
}

fn val<T: Into<f64>>(v: Option<T>) -> f32 {
    v.map_or(f32::NAN, |x| x.into() as f32)
}

impl History {
    /// Agrega un punto a las series de las fuentes que acaban de muestrearse.
    pub fn record(&mut self, sampled: SourceSet, s: &Snapshot) {
        if sampled.contains(SourceId::Cpu) {
            self.cpu.push(val(s.cpu.usage));
        }
        if sampled.contains(SourceId::Memory) {
            let pct = match (s.memory.used, s.memory.total) {
                (Some(u), Some(t)) if t > 0 => Some(u as f64 / t as f64 * 100.0),
                _ => None,
            };
            self.memory.push(val(pct));
        }
        if sampled.contains(SourceId::Disk) {
            self.disk_read.push(val(s.disk.read_bps));
            self.disk_write.push(val(s.disk.write_bps));
        }
        if sampled.contains(SourceId::Network) {
            self.net_down.push(val(s.net.down_bps));
            self.net_up.push(val(s.net.up_bps));
        }
        if sampled.contains(SourceId::Gpu) {
            self.gpu.push(val(s.gpus.first().and_then(|g| g.usage)));
        }
        if sampled.contains(SourceId::Thermal) {
            self.cpu_temp.push(val(s.cpu.temp_c));
        }
        if sampled.contains(SourceId::Ping) {
            self.ping
                .push(val(s.ping.first().and_then(|p| p.latency_ms)));
        }
        if sampled.contains(SourceId::GameFps) {
            self.game_fps.push(val(s.fps.game));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_only_sampled_sources() {
        let mut h = History::default();
        let mut s = Snapshot::default();
        s.cpu.usage = Some(42.0);
        s.memory.total = Some(1000);
        s.memory.used = Some(250);
        let mut set = SourceSet::EMPTY;
        set.insert(SourceId::Cpu);
        h.record(set, &s);
        assert_eq!(h.cpu.latest(), Some(42.0));
        assert!(h.memory.is_empty());

        set.insert(SourceId::Memory);
        h.record(set, &s);
        assert_eq!(h.memory.latest(), Some(25.0));
        assert_eq!(h.cpu.len(), 2);
    }

    #[test]
    fn missing_values_are_nan_not_zero() {
        let mut h = History::default();
        let mut set = SourceSet::EMPTY;
        set.insert(SourceId::Disk);
        h.record(set, &Snapshot::default());
        assert!(h.disk_read.latest().unwrap().is_nan());
    }
}

//! Modos de funcionamiento e intervalos de muestreo (docs/ARQUITECTURA.md §5.2).

use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use crate::SourceId;

/// Menor intervalo permitido: protege el presupuesto de consumo de una configuración extrema.
pub const MIN_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Panel completo visible.
    Visible,
    /// Widget compacto visible.
    Compact,
    /// Minimizada, oculta o en la bandeja.
    Background,
}

/// Configuración de una fuente. `None` en un intervalo significa "no se consulta en ese modo".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceConfig {
    pub enabled: bool,
    pub visible: Option<Duration>,
    pub compact: Option<Duration>,
    pub background: Option<Duration>,
}

impl SourceConfig {
    const fn new(visible: Option<u64>, compact: Option<u64>, background: Option<u64>) -> Self {
        const fn secs(s: Option<u64>) -> Option<Duration> {
            match s {
                Some(s) => Some(Duration::from_secs(s)),
                None => None,
            }
        }
        Self {
            enabled: true,
            visible: secs(visible),
            compact: secs(compact),
            background: secs(background),
        }
    }

    /// Intervalo efectivo en un modo: `None` si la fuente está desactivada o apagada en él.
    pub fn interval(&self, mode: Mode) -> Option<Duration> {
        if !self.enabled {
            return None;
        }
        let iv = match mode {
            Mode::Visible => self.visible,
            Mode::Compact => self.compact,
            Mode::Background => self.background,
        };
        iv.map(|d| d.max(MIN_INTERVAL))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    sources: [SourceConfig; SourceId::COUNT],
    /// Destinos del ping. Solo direcciones IP: resolver nombres bloquearía el hilo recolector.
    pub ping_hosts: Vec<IpAddr>,
}

impl Config {
    pub fn get(&self, id: SourceId) -> &SourceConfig {
        &self.sources[id.index()]
    }

    pub fn get_mut(&mut self, id: SourceId) -> &mut SourceConfig {
        &mut self.sources[id.index()]
    }
}

impl Default for Config {
    /// Valores por defecto de la tabla de docs/ARQUITECTURA.md §5.2.
    fn default() -> Self {
        let mut sources = [SourceConfig::new(Some(1), Some(5), Some(10)); SourceId::COUNT];
        sources[SourceId::Cpu.index()] = SourceConfig::new(Some(1), Some(5), Some(10));
        sources[SourceId::CpuCores.index()] = SourceConfig::new(Some(1), None, None);
        sources[SourceId::Memory.index()] = SourceConfig::new(Some(1), Some(5), Some(10));
        // El modo compacto solo consulta lo que su widget muestra (CPU, RAM, GPU, temperatura de
        // CPU y ping); disco, red y FPS no se consultan en él.
        sources[SourceId::Disk.index()] = SourceConfig::new(Some(1), None, None);
        sources[SourceId::Network.index()] = SourceConfig::new(Some(1), None, None);
        sources[SourceId::Gpu.index()] = SourceConfig::new(Some(1), Some(5), None);
        sources[SourceId::Thermal.index()] = SourceConfig::new(Some(2), Some(5), None);
        sources[SourceId::Ping.index()] = SourceConfig::new(Some(5), Some(5), None);
        sources[SourceId::AppFps.index()] = SourceConfig::new(Some(1), None, None);
        // Espacio de discos y datos de red: cambian despacio, cada 10 s basta. No van en compacto.
        sources[SourceId::DiskSpace.index()] = SourceConfig::new(Some(10), None, None);
        sources[SourceId::NetInfo.index()] = SourceConfig::new(Some(10), None, None);
        // Autodiagnóstico: solo cuando el usuario enciende su widget.
        sources[SourceId::SelfStat.index()] = SourceConfig {
            enabled: false,
            ..SourceConfig::new(Some(2), None, None)
        };
        // Módulo opcional: solo se activa a petición del usuario (CLAUDE.md, presupuesto).
        sources[SourceId::GameFps.index()] = SourceConfig {
            enabled: false,
            ..SourceConfig::new(Some(1), None, None)
        };
        Self {
            sources,
            ping_hosts: vec![
                IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
                IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_the_architecture_table() {
        let c = Config::default();
        let cpu = c.get(SourceId::Cpu);
        assert_eq!(cpu.interval(Mode::Visible), Some(Duration::from_secs(1)));
        assert_eq!(cpu.interval(Mode::Compact), Some(Duration::from_secs(5)));
        assert_eq!(
            cpu.interval(Mode::Background),
            Some(Duration::from_secs(10))
        );
        let cores = c.get(SourceId::CpuCores);
        assert_eq!(cores.interval(Mode::Compact), None);
        assert_eq!(c.get(SourceId::Disk).interval(Mode::Background), None);
        assert_eq!(c.get(SourceId::Disk).interval(Mode::Compact), None);
        assert_eq!(c.get(SourceId::Network).interval(Mode::Compact), None);
        assert_eq!(
            c.get(SourceId::Gpu).interval(Mode::Compact),
            Some(Duration::from_secs(5))
        );
        let thermal = c.get(SourceId::Thermal);
        assert_eq!(
            thermal.interval(Mode::Visible),
            Some(Duration::from_secs(2))
        );
        assert_eq!(thermal.interval(Mode::Background), None);
        assert_eq!(c.get(SourceId::Gpu).interval(Mode::Background), None);
        assert_eq!(
            c.get(SourceId::Ping).interval(Mode::Visible),
            Some(Duration::from_secs(5))
        );
        assert_eq!(c.ping_hosts.len(), 2);
    }

    #[test]
    fn optional_modules_are_off_by_default() {
        let c = Config::default();
        for id in [SourceId::GameFps, SourceId::SelfStat] {
            for m in [Mode::Visible, Mode::Compact, Mode::Background] {
                assert_eq!(c.get(id).interval(m), None);
            }
        }
    }

    #[test]
    fn disabled_source_has_no_interval() {
        let mut c = Config::default();
        c.get_mut(SourceId::Memory).enabled = false;
        for m in [Mode::Visible, Mode::Compact, Mode::Background] {
            assert_eq!(c.get(SourceId::Memory).interval(m), None);
        }
    }

    #[test]
    fn interval_is_clamped_to_the_minimum() {
        let mut c = Config::default();
        c.get_mut(SourceId::Cpu).visible = Some(Duration::from_millis(10));
        assert_eq!(
            c.get(SourceId::Cpu).interval(Mode::Visible),
            Some(MIN_INTERVAL)
        );
    }
}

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
    /// Una entrada por GPU detectada. Vacío si no hay ninguna o la fuente no existe.
    pub gpus: Vec<Gpu>,
    pub thermal: Thermal,
    /// Un elemento por host de ping configurado.
    pub ping: Vec<PingHost>,
    pub fps: Fps,
    pub self_stat: SelfStat,
    /// Un elemento por disco o partición con un sistema de archivos real.
    pub disk_space: Vec<DiskSpace>,
    pub net_info: NetInfo,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cpu {
    /// Uso total, 0–100 (% de la capacidad de todos los núcleos).
    pub usage: Option<f32>,
    /// Un elemento por núcleo lógico. Vacío hasta que `CpuCores` se detecta.
    pub cores: Vec<Core>,
    /// Temperatura del paquete o del die en °C. La escribe la fuente `Thermal`.
    pub temp_c: Option<f32>,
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GpuVendor {
    Amd,
    Nvidia,
    Intel,
    #[default]
    Other,
}

/// Estado de energía de la GPU. Una GPU dedicada en reposo (runtime suspend) no se consulta:
/// leerla la despertaría y la app alteraría el consumo que mide.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GpuPower {
    #[default]
    Unknown,
    Active,
    Suspended,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gpu {
    /// Nombre legible. Se fija al detectar el hardware.
    pub name: String,
    pub vendor: GpuVendor,
    pub power: GpuPower,
    /// Uso del motor principal, 0–100.
    pub usage: Option<f32>,
    /// Memoria dedicada (VRAM), en bytes.
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    /// Memoria del sistema que usa la GPU (GTT en Linux, memoria compartida en Windows), en bytes.
    /// En una GPU integrada es la cifra importante: su VRAM reservada suele ser pequeña.
    pub shared_used: Option<u64>,
    pub shared_total: Option<u64>,
    pub temp_c: Option<f32>,
    /// Frecuencia actual del núcleo gráfico.
    pub freq_mhz: Option<u32>,
    pub fan_rpm: Option<u32>,
    /// Velocidad del ventilador en % (NVML no siempre da RPM).
    pub fan_pct: Option<f32>,
}

impl Gpu {
    /// Vuelve a N/D las lecturas y conserva la identidad (nombre, fabricante y totales).
    pub fn clear_readings(&mut self) {
        self.power = GpuPower::Unknown;
        self.usage = None;
        self.vram_used = None;
        self.shared_used = None;
        self.temp_c = None;
        self.freq_mhz = None;
        self.fan_rpm = None;
        self.fan_pct = None;
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TempKind {
    Cpu,
    Disk,
    /// Placa base, chipset o controlador de ventiladores.
    Board,
    #[default]
    Other,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TempSensor {
    /// Etiqueta legible ("k10temp Tctl", "nvme Composite"). Se fija al detectar.
    pub label: String,
    pub kind: TempKind,
    pub temp_c: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fan {
    pub label: String,
    pub rpm: Option<u32>,
}

/// Sensores de temperatura y ventiladores que no pertenecen a una GPU (las GPU llevan los suyos).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Thermal {
    pub sensors: Vec<TempSensor>,
    pub fans: Vec<Fan>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PingHost {
    /// Dirección tal como se configuró ("1.1.1.1").
    pub host: String,
    /// Tiempo de ida y vuelta de la última respuesta, en ms.
    pub latency_ms: Option<f32>,
    /// Variación media entre respuestas consecutivas de la ventana, en ms.
    pub jitter_ms: Option<f32>,
    /// % de paquetes sin respuesta en la ventana (últimos envíos).
    pub loss_pct: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fps {
    /// Cuadros por segundo que dibuja la interfaz de Atalaya.
    pub app: Option<f32>,
    /// FPS del juego seguido por el módulo opcional (PresentMon / MangoHud).
    pub game: Option<f32>,
    /// Nombre del programa al que corresponde `game`.
    pub game_name: Option<String>,
}

/// Consumo del propio proceso de Atalaya, medido como lo define el presupuesto
/// (docs/ARQUITECTURA.md §1): CPU en % de un núcleo; RAM como PSS en Linux y *private working
/// set* en Windows.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SelfStat {
    pub cpu_pct: Option<f32>,
    pub ram_bytes: Option<u64>,
}

/// Espacio de un disco o partición, en bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiskSpace {
    /// Punto de montaje en Linux (`/`, `/home`) o letra de unidad en Windows (`C:`).
    pub name: String,
    pub used: u64,
    pub total: u64,
}

/// Interfaz de red principal y sus direcciones. `None` = N/D (sin interfaz activa).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetInfo {
    pub iface: Option<String>,
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
}

impl Snapshot {
    /// Vuelve a "N/D" los campos de una fuente (por ejemplo, al desactivarla).
    /// Conserva el tamaño de los vectores y las etiquetas para no reasignar.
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
            SourceId::Gpu => self.gpus.iter_mut().for_each(Gpu::clear_readings),
            SourceId::Thermal => {
                self.cpu.temp_c = None;
                self.thermal
                    .sensors
                    .iter_mut()
                    .for_each(|t| t.temp_c = None);
                self.thermal.fans.iter_mut().for_each(|f| f.rpm = None);
            }
            SourceId::Ping => {
                for p in &mut self.ping {
                    p.latency_ms = None;
                    p.jitter_ms = None;
                    p.loss_pct = None;
                }
            }
            SourceId::SelfStat => self.self_stat = SelfStat::default(),
            SourceId::DiskSpace => self.disk_space.clear(),
            SourceId::NetInfo => self.net_info = NetInfo::default(),
            SourceId::AppFps => self.fps.app = None,
            SourceId::GameFps => {
                self.fps.game = None;
                self.fps.game_name = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_gpu_keeps_identity() {
        let mut s = Snapshot::default();
        s.gpus.push(Gpu {
            name: "Radeon".into(),
            vendor: GpuVendor::Amd,
            power: GpuPower::Active,
            usage: Some(12.0),
            vram_total: Some(512),
            vram_used: Some(100),
            ..Default::default()
        });
        s.clear(SourceId::Gpu);
        let g = &s.gpus[0];
        assert_eq!(g.name, "Radeon");
        assert_eq!(g.vram_total, Some(512));
        assert_eq!(
            (g.usage, g.vram_used, g.power),
            (None, None, GpuPower::Unknown)
        );
    }

    #[test]
    fn clearing_thermal_keeps_labels() {
        let mut s = Snapshot::default();
        s.cpu.temp_c = Some(50.0);
        s.thermal.sensors.push(TempSensor {
            label: "nvme".into(),
            kind: TempKind::Disk,
            temp_c: Some(30.0),
        });
        s.thermal.fans.push(Fan {
            label: "fan1".into(),
            rpm: Some(0),
        });
        s.clear(SourceId::Thermal);
        assert_eq!(s.cpu.temp_c, None);
        assert_eq!(s.thermal.sensors[0].label, "nvme");
        assert_eq!(s.thermal.sensors[0].temp_c, None);
        assert_eq!(s.thermal.fans[0].rpm, None);
    }
}

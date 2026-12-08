//! GPUs NVIDIA por NVML (Linux y Windows).
//!
//! La biblioteca del driver (`libnvidia-ml.so.1` / `nvml.dll`) se carga en tiempo de ejecución:
//! sin driver de NVIDIA, `init()` devuelve `None` y nada más cambia. NVML se inicializa una vez y
//! la conexión queda abierta; no se lanza `nvidia-smi` ni ningún otro proceso.

use std::ffi::OsStr;

use atalaya_core::{Gpu, GpuVendor};
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::Nvml;

#[cfg(target_os = "linux")]
const LIB: &str = "libnvidia-ml.so.1";
#[cfg(windows)]
const LIB: &str = "nvml.dll";

pub struct Nvidia {
    nvml: Nvml,
}

impl Nvidia {
    pub fn init() -> Option<Self> {
        let nvml = Nvml::builder().lib_path(OsStr::new(LIB)).init().ok()?;
        Some(Self { nvml })
    }

    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn count(&self) -> u32 {
        self.nvml.device_count().unwrap_or(0)
    }

    /// Índice NVML de la GPU con ese bus PCI (formato de sysfs, `0000:01:00.0`).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn index_of_bus(&self, bus: &str) -> Option<u32> {
        let dev = self
            .nvml
            .device_by_pci_bus_id(bus)
            .or_else(|_| self.nvml.device_by_pci_bus_id(format!("0000{bus}")))
            .ok()?;
        dev.index().ok()
    }

    /// Datos fijos: nombre y VRAM total. Se llama una vez por GPU (asigna el nombre).
    pub fn identify(&self, index: u32, g: &mut Gpu) {
        let Ok(dev) = self.nvml.device_by_index(index) else {
            return;
        };
        g.vendor = GpuVendor::Nvidia;
        if let Ok(name) = dev.name() {
            g.name = name;
        }
        if let Ok(m) = dev.memory_info() {
            g.vram_total = Some(m.total);
        }
    }

    /// Lecturas variables. Un dato que el modelo no expone (p. ej. ventilador en un portátil)
    /// queda en N/D.
    pub fn read(&self, index: u32, g: &mut Gpu) {
        let Ok(dev) = self.nvml.device_by_index(index) else {
            g.clear_readings();
            return;
        };
        g.usage = dev.utilization_rates().ok().map(|u| u.gpu as f32);
        match dev.memory_info() {
            Ok(m) => {
                g.vram_used = Some(m.used);
                g.vram_total = Some(m.total);
            }
            Err(_) => g.vram_used = None,
        }
        g.temp_c = dev
            .temperature(TemperatureSensor::Gpu)
            .ok()
            .map(|t| t as f32);
        g.freq_mhz = dev.clock_info(Clock::Graphics).ok();
        g.fan_pct = dev.fan_speed(0).ok().map(|p| p as f32);
    }
}

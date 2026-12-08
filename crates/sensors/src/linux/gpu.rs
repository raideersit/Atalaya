//! GPUs en Linux: AMD (amdgpu) e Intel (i915/xe) por sysfs; NVIDIA por NVML.
//!
//! Regla clave: una GPU dedicada en reposo (`power/runtime_status = suspended`) **no se consulta**.
//! Leer `gpu_busy_percent`, la VRAM o NVML la despertaría, y Atalaya estaría gastando batería y
//! alterando justo lo que mide. Se muestra como "en reposo" y sus lecturas quedan en N/D.

use std::path::{Path, PathBuf};
use std::time::Instant;

use atalaya_core::{Cost, Gpu, GpuPower, GpuVendor, Snapshot, Source, SourceId};

use super::hwmon::{indexed_entries, read_trim};
use super::parse;
use super::sources::ProcFile;
use crate::nvml::Nvidia;

/// Ubicaciones habituales de la base de nombres PCI (Fedora, Debian/Ubuntu, otras).
const PCI_IDS: [&str; 3] = [
    "/usr/share/hwdata/pci.ids",
    "/usr/share/misc/pci.ids",
    "/usr/share/pci.ids",
];

pub(super) struct Gpus {
    root: PathBuf,
    pci_ids: Vec<PathBuf>,
    devs: Vec<Dev>,
    nvidia: Option<Nvidia>,
}

struct Dev {
    runtime_status: Option<ProcFile>,
    kind: Kind,
}

enum Kind {
    Amd {
        dir: PathBuf,
        totals_read: bool,
        busy: Option<ProcFile>,
        vram: Option<ProcFile>,
        gtt: Option<ProcFile>,
        temp: Option<ProcFile>,
        freq: Option<ProcFile>,
        fan: Option<ProcFile>,
    },
    Intel {
        freq: Option<ProcFile>,
        temp: Option<ProcFile>,
    },
    Nvidia {
        bus: String,
        index: Option<u32>,
        identified: bool,
    },
}

impl Gpus {
    pub(super) fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            pci_ids: PCI_IDS.iter().map(PathBuf::from).collect(),
            devs: Vec::new(),
            nvidia: None,
        }
    }

    #[cfg(test)]
    fn with_pci_ids(mut self, p: &Path) -> Self {
        self.pci_ids = vec![p.to_owned()];
        self
    }

    fn lookup_name(&self, vendor: &str, device: &str) -> String {
        for p in &self.pci_ids {
            if let Ok(text) = std::fs::read_to_string(p) {
                if let Some(n) = parse::pci_ids_lookup(text.lines(), vendor, device) {
                    return n;
                }
            }
        }
        let v = match vendor {
            "1002" => "AMD",
            "10de" => "NVIDIA",
            "8086" => "Intel",
            _ => vendor,
        };
        format!("{v} GPU {device}")
    }
}

fn open(p: &Path) -> Option<ProcFile> {
    ProcFile::open(p.to_str()?, 32)
}

/// Primer `hwmon/hwmonN` de un dispositivo PCI.
fn hwmon_dir(dev: &Path) -> Option<PathBuf> {
    let base = dev.join("hwmon");
    let n = *indexed_entries(&base, "hwmon", "").first()?;
    Some(base.join(format!("hwmon{n}")))
}

fn read_num(f: &mut Option<ProcFile>) -> Option<u64> {
    f.as_mut()?.read().and_then(parse::parse_u64)
}

impl Source for Gpus {
    fn id(&self) -> SourceId {
        SourceId::Gpu
    }

    fn cost(&self) -> Cost {
        Cost::Medium
    }

    fn probe(&mut self, snap: &mut Snapshot) -> bool {
        let base = self.root.join("bus/pci/devices");
        let mut entries: Vec<(String, PathBuf)> = std::fs::read_dir(&base)
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let e = e.ok()?;
                Some((e.file_name().into_string().ok()?, e.path()))
            })
            .collect();
        entries.sort();

        let mut gpus = Vec::new();
        for (bus, dir) in entries {
            // Clase PCI 0x03xxxx = controlador de pantalla (VGA, 3D u otro).
            if !read_trim(&dir.join("class")).is_some_and(|c| c.starts_with("0x03")) {
                continue;
            }
            let hex = |f: &str| {
                read_trim(&dir.join(f))
                    .map(|s| s.trim_start_matches("0x").to_ascii_lowercase())
                    .unwrap_or_default()
            };
            let (vendor_id, device_id) = (hex("vendor"), hex("device"));
            let driver = std::fs::read_link(dir.join("driver"))
                .ok()
                .and_then(|p| p.file_name()?.to_str().map(str::to_owned))
                .unwrap_or_default();

            let (vendor, kind) = match driver.as_str() {
                "amdgpu" => {
                    let hw = hwmon_dir(&dir);
                    let hw_file = |f: &str| hw.as_ref().and_then(|h| open(&h.join(f)));
                    (
                        GpuVendor::Amd,
                        Kind::Amd {
                            busy: open(&dir.join("gpu_busy_percent")),
                            vram: open(&dir.join("mem_info_vram_used")),
                            gtt: open(&dir.join("mem_info_gtt_used")),
                            temp: hw_file("temp1_input"),
                            freq: hw_file("freq1_input"),
                            fan: hw_file("fan1_input"),
                            dir: dir.clone(),
                            totals_read: false,
                        },
                    )
                }
                "i915" | "xe" => {
                    // i915: drm/cardN/gt_act_freq_mhz. xe: tile0/gt0/freq0/act_freq.
                    let card = indexed_entries(&dir.join("drm"), "card", "")
                        .first()
                        .map(|n| dir.join(format!("drm/card{n}")));
                    let freq = card
                        .as_ref()
                        .and_then(|c| {
                            open(&c.join("gt_act_freq_mhz"))
                                .or_else(|| open(&c.join("gt_cur_freq_mhz")))
                        })
                        .or_else(|| open(&dir.join("tile0/gt0/freq0/act_freq")));
                    let temp = hwmon_dir(&dir).and_then(|h| open(&h.join("temp1_input")));
                    (GpuVendor::Intel, Kind::Intel { freq, temp })
                }
                "nvidia" => (
                    GpuVendor::Nvidia,
                    Kind::Nvidia {
                        bus: bus.clone(),
                        index: None,
                        identified: false,
                    },
                ),
                // nouveau, radeon, vfio-pci o sin driver: no hay forma fiable de leerlas.
                _ => continue,
            };
            gpus.push(Gpu {
                name: self.lookup_name(&vendor_id, &device_id),
                vendor,
                ..Default::default()
            });
            self.devs.push(Dev {
                runtime_status: ProcFile::open(
                    dir.join("power/runtime_status")
                        .to_str()
                        .unwrap_or_default(),
                    32,
                ),
                kind,
            });
        }

        // NVML solo se carga si hay una NVIDIA con el driver propietario.
        if self
            .devs
            .iter()
            .any(|d| matches!(d.kind, Kind::Nvidia { .. }))
        {
            self.nvidia = Nvidia::init();
        }
        snap.gpus = gpus;
        !self.devs.is_empty()
    }

    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        for (dev, g) in self.devs.iter_mut().zip(&mut out.gpus) {
            let power = match dev
                .runtime_status
                .as_mut()
                .and_then(|f| f.read())
                .map(str::trim)
            {
                Some("suspended") => GpuPower::Suspended,
                Some("active") => GpuPower::Active,
                _ => GpuPower::Unknown,
            };
            if power == GpuPower::Suspended {
                g.clear_readings();
                g.power = power;
                continue;
            }
            match &mut dev.kind {
                Kind::Amd {
                    dir,
                    totals_read,
                    busy,
                    vram,
                    gtt,
                    temp,
                    freq,
                    fan,
                } => {
                    // Los totales se leen con la GPU despierta, no en probe (podría estar en reposo).
                    if !*totals_read {
                        let total =
                            |f: &str| read_trim(&dir.join(f)).and_then(|s| parse::parse_u64(&s));
                        g.vram_total = total("mem_info_vram_total");
                        g.shared_total = total("mem_info_gtt_total");
                        *totals_read = true;
                    }
                    g.usage = read_num(busy).map(|v| v as f32);
                    g.vram_used = read_num(vram);
                    g.shared_used = read_num(gtt);
                    g.temp_c = temp
                        .as_mut()
                        .and_then(|f| f.read())
                        .and_then(parse::parse_millideg);
                    // freq1_input viene en Hz.
                    g.freq_mhz = read_num(freq).and_then(|hz| u32::try_from(hz / 1_000_000).ok());
                    g.fan_rpm = read_num(fan).and_then(|r| u32::try_from(r).ok());
                }
                Kind::Intel { freq, temp } => {
                    // El uso del motor necesita la PMU de perf (CAP_PERFMON): queda en N/D.
                    g.usage = None;
                    g.freq_mhz = read_num(freq).and_then(|m| u32::try_from(m).ok());
                    g.temp_c = temp
                        .as_mut()
                        .and_then(|f| f.read())
                        .and_then(parse::parse_millideg);
                }
                Kind::Nvidia {
                    bus,
                    index,
                    identified,
                } => match &self.nvidia {
                    Some(nv) => {
                        if index.is_none() {
                            *index = nv.index_of_bus(bus);
                        }
                        match *index {
                            Some(ix) => {
                                if !*identified {
                                    nv.identify(ix, g);
                                    *identified = true;
                                }
                                nv.read(ix, g);
                            }
                            None => g.clear_readings(),
                        }
                    }
                    None => g.clear_readings(),
                },
            }
            g.power = power;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::testfs::FakeFs;

    const AMD: &str = "bus/pci/devices/0000:05:00.0";

    fn amd_apu(fs: &FakeFs) {
        fs.file(&format!("{AMD}/class"), "0x030000");
        fs.file(&format!("{AMD}/vendor"), "0x1002");
        fs.file(&format!("{AMD}/device"), "0x1636");
        fs.link(&format!("{AMD}/driver"), "drivers/amdgpu");
        fs.file(&format!("{AMD}/power/runtime_status"), "active");
        fs.file(&format!("{AMD}/gpu_busy_percent"), "12");
        fs.file(&format!("{AMD}/mem_info_vram_used"), "104857600");
        fs.file(&format!("{AMD}/mem_info_vram_total"), "536870912");
        fs.file(&format!("{AMD}/mem_info_gtt_used"), "209715200");
        fs.file(&format!("{AMD}/mem_info_gtt_total"), "3818782720");
        fs.file(&format!("{AMD}/hwmon/hwmon4/temp1_input"), "45000");
        fs.file(&format!("{AMD}/hwmon/hwmon4/freq1_input"), "400000000");
        fs.file("pci.ids", "1002  AMD\n\t1636  Renoir\n");
    }

    #[test]
    fn reads_amd_and_ignores_non_display_devices() {
        let fs = FakeFs::new("gpu-amd");
        amd_apu(&fs);
        // Un dispositivo que no es de pantalla (clase 0x01: almacenamiento) no cuenta.
        fs.file("bus/pci/devices/0000:01:00.0/class", "0x010802");
        let mut g = Gpus::new(fs.root()).with_pci_ids(&fs.root().join("pci.ids"));
        let mut s = Snapshot::default();
        assert!(g.probe(&mut s));
        assert_eq!(s.gpus.len(), 1);
        assert_eq!(s.gpus[0].name, "Renoir");
        assert_eq!(s.gpus[0].vendor, GpuVendor::Amd);

        g.sample(Instant::now(), &mut s);
        let x = &s.gpus[0];
        assert_eq!(x.power, GpuPower::Active);
        assert_eq!(x.usage, Some(12.0));
        assert_eq!(x.vram_used, Some(100 << 20));
        assert_eq!(x.vram_total, Some(512 << 20));
        assert_eq!(x.shared_used, Some(200 << 20));
        assert_eq!(x.temp_c, Some(45.0));
        assert_eq!(x.freq_mhz, Some(400));
        assert_eq!(x.fan_rpm, None, "una APU no tiene ventilador propio");
    }

    #[test]
    fn suspended_gpu_is_not_read() {
        let fs = FakeFs::new("gpu-suspended");
        amd_apu(&fs);
        fs.file(&format!("{AMD}/power/runtime_status"), "suspended");
        let mut g = Gpus::new(fs.root());
        let mut s = Snapshot::default();
        assert!(g.probe(&mut s));
        g.sample(Instant::now(), &mut s);
        let x = &s.gpus[0];
        assert_eq!(x.power, GpuPower::Suspended);
        assert_eq!((x.usage, x.vram_used, x.temp_c), (None, None, None));
        assert_eq!(
            x.vram_total, None,
            "ni siquiera los totales: leerlos la despertaría"
        );

        // Al despertar (por otro programa) vuelve a leerse.
        fs.file(&format!("{AMD}/power/runtime_status"), "active");
        g.sample(Instant::now(), &mut s);
        assert_eq!(s.gpus[0].usage, Some(12.0));
        assert_eq!(s.gpus[0].vram_total, Some(512 << 20));
    }

    #[test]
    fn intel_has_frequency_but_no_usage() {
        let fs = FakeFs::new("gpu-intel");
        let d = "bus/pci/devices/0000:00:02.0";
        fs.file(&format!("{d}/class"), "0x030000");
        fs.file(&format!("{d}/vendor"), "0x8086");
        fs.file(&format!("{d}/device"), "0x3e9b");
        fs.link(&format!("{d}/driver"), "drivers/i915");
        fs.file(&format!("{d}/drm/card0/gt_act_freq_mhz"), "350");
        let mut g = Gpus::new(fs.root()).with_pci_ids(Path::new("/nonexistent"));
        let mut s = Snapshot::default();
        assert!(g.probe(&mut s));
        assert_eq!(s.gpus[0].name, "Intel GPU 3e9b");
        g.sample(Instant::now(), &mut s);
        assert_eq!(s.gpus[0].freq_mhz, Some(350));
        assert_eq!(s.gpus[0].usage, None);
        assert_eq!(s.gpus[0].power, GpuPower::Unknown);
    }

    #[test]
    fn nvidia_without_driver_library_is_listed_as_nd() {
        let fs = FakeFs::new("gpu-nvidia");
        let d = "bus/pci/devices/0000:01:00.0";
        fs.file(&format!("{d}/class"), "0x030200");
        fs.file(&format!("{d}/vendor"), "0x10de");
        fs.file(&format!("{d}/device"), "0x1c8d");
        fs.link(&format!("{d}/driver"), "drivers/nvidia");
        fs.file(&format!("{d}/power/runtime_status"), "active");
        let mut g = Gpus::new(fs.root()).with_pci_ids(Path::new("/nonexistent"));
        let mut s = Snapshot::default();
        assert!(g.probe(&mut s));
        g.sample(Instant::now(), &mut s);
        assert_eq!(s.gpus[0].vendor, GpuVendor::Nvidia);
        assert_eq!(s.gpus[0].usage, None);
    }

    #[test]
    fn nouveau_and_unbound_devices_are_skipped() {
        let fs = FakeFs::new("gpu-nouveau");
        let d = "bus/pci/devices/0000:01:00.0";
        fs.file(&format!("{d}/class"), "0x030000");
        fs.file(&format!("{d}/vendor"), "0x10de");
        fs.link(&format!("{d}/driver"), "drivers/nouveau");
        let mut g = Gpus::new(fs.root());
        assert!(!g.probe(&mut Snapshot::default()));
    }
}

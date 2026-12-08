use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::time::Instant;

use atalaya_core::{cpu_usage, CpuTimes, RateCalc, Snapshot, Source, SourceId};

use super::parse;

pub fn sources() -> Vec<Box<dyn Source>> {
    vec![
        Box::new(Cpu::default()),
        Box::new(CpuCores::default()),
        Box::new(Memory::default()),
        Box::new(Disk::default()),
        Box::new(Network::default()),
    ]
}

/// Archivo de `/proc` o sysfs abierto una vez, con búfer propio reutilizable.
pub(super) struct ProcFile {
    file: File,
    buf: Vec<u8>,
}

impl ProcFile {
    pub(super) fn open(path: &str, capacity: usize) -> Option<Self> {
        Some(Self {
            file: File::open(path).ok()?,
            buf: vec![0; capacity],
        })
    }

    /// Relee desde el principio. Las líneas que importan van primero, así que basta un búfer
    /// acotado aunque el archivo sea mayor.
    pub(super) fn read(&mut self) -> Option<&str> {
        let n = self.file.read_at(&mut self.buf, 0).ok()?;
        std::str::from_utf8(&self.buf[..n]).ok()
    }
}

#[derive(Default)]
struct Cpu {
    file: Option<ProcFile>,
    prev: Option<CpuTimes>,
}

impl Source for Cpu {
    fn id(&self) -> SourceId {
        SourceId::Cpu
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        self.file = ProcFile::open("/proc/stat", 32 * 1024);
        self.file.is_some()
    }

    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        let Some(text) = self.file.as_mut().and_then(|f| f.read()) else {
            out.cpu.usage = None;
            return;
        };
        let mut total = None;
        parse::parse_stat(text, |id, t| {
            if id.is_none() {
                total = Some(t);
            }
        });
        out.cpu.usage = match (self.prev, total) {
            (Some(p), Some(c)) => cpu_usage(p, c),
            _ => None,
        };
        self.prev = total;
    }
}

#[derive(Default)]
struct CpuCores {
    stat: Option<ProcFile>,
    /// Índice de núcleo lógico de cada posición de `Snapshot::cpu.cores`.
    ids: Vec<usize>,
    prev: Vec<Option<CpuTimes>>,
    cur: Vec<Option<CpuTimes>>,
    freq: Vec<Option<ProcFile>>,
}

impl Source for CpuCores {
    fn id(&self) -> SourceId {
        SourceId::CpuCores
    }

    fn probe(&mut self, snap: &mut Snapshot) -> bool {
        let Some(mut stat) = ProcFile::open("/proc/stat", 32 * 1024) else {
            return false;
        };
        let Some(text) = stat.read() else {
            return false;
        };
        parse::parse_stat(text, |id, _| self.ids.extend(id));
        if self.ids.is_empty() {
            return false;
        }
        self.freq = self
            .ids
            .iter()
            .map(|n| {
                ProcFile::open(
                    &format!("/sys/devices/system/cpu/cpu{n}/cpufreq/scaling_cur_freq"),
                    64,
                )
            })
            .collect();
        self.prev = vec![None; self.ids.len()];
        self.cur = vec![None; self.ids.len()];
        snap.cpu.cores.clear();
        snap.cpu.cores.resize(self.ids.len(), Default::default());
        self.stat = Some(stat);
        true
    }

    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        let Some(text) = self.stat.as_mut().and_then(|f| f.read()) else {
            return;
        };
        self.cur.fill(None);
        let ids = &self.ids;
        let cur = &mut self.cur;
        parse::parse_stat(text, |id, t| {
            if let Some(pos) = id.and_then(|n| ids.iter().position(|&x| x == n)) {
                cur[pos] = Some(t);
            }
        });
        for (i, core) in out.cpu.cores.iter_mut().enumerate() {
            core.usage = match (self.prev[i], self.cur[i]) {
                (Some(p), Some(c)) => cpu_usage(p, c),
                _ => None,
            };
            core.freq_mhz = self.freq[i]
                .as_mut()
                .and_then(|f| f.read())
                .and_then(|s| s.trim().parse::<u32>().ok())
                .map(|khz| khz / 1000);
        }
        std::mem::swap(&mut self.prev, &mut self.cur);
    }
}

#[derive(Default)]
struct Memory {
    file: Option<ProcFile>,
}

impl Source for Memory {
    fn id(&self) -> SourceId {
        SourceId::Memory
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        self.file = ProcFile::open("/proc/meminfo", 8 * 1024);
        self.file.is_some()
    }

    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        let m = self
            .file
            .as_mut()
            .and_then(|f| f.read())
            .map(parse::parse_meminfo);
        let Some(m) = m else {
            out.memory = Default::default();
            return;
        };
        let mem = &mut out.memory;
        mem.total = m.total;
        mem.available = m.available;
        mem.used = m.total.zip(m.available).map(|(t, a)| t.saturating_sub(a));
        mem.swap_total = m.swap_total;
        mem.swap_used = m
            .swap_total
            .zip(m.swap_free)
            .map(|(t, f)| t.saturating_sub(f));
    }
}

#[derive(Default)]
struct Disk {
    file: Option<ProcFile>,
    names: Vec<String>,
    read: RateCalc,
    write: RateCalc,
}

impl Source for Disk {
    fn id(&self) -> SourceId {
        SourceId::Disk
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        // /sys/block lista solo discos completos (las particiones son subdirectorios).
        let Ok(dir) = std::fs::read_dir("/sys/block") else {
            return false;
        };
        self.names = dir
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| parse::is_physical_disk(n))
            .collect();
        if self.names.is_empty() {
            return false;
        }
        self.file = ProcFile::open("/proc/diskstats", 64 * 1024);
        self.file.is_some()
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        let Some(text) = self.file.as_mut().and_then(|f| f.read()) else {
            out.disk = Default::default();
            return;
        };
        let (r, w, found) = parse::parse_diskstats(text, &self.names);
        if found == 0 {
            out.disk = Default::default();
            return;
        }
        out.disk.read_bps = self.read.update(now, r);
        out.disk.write_bps = self.write.update(now, w);
    }
}

#[derive(Default)]
struct Network {
    file: Option<ProcFile>,
    /// Caché de qué interfaces son físicas; se consulta sysfs solo la primera vez que aparece un nombre.
    known: Vec<(String, bool)>,
    rx: RateCalc,
    tx: RateCalc,
}

impl Source for Network {
    fn id(&self) -> SourceId {
        SourceId::Network
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        self.file = ProcFile::open("/proc/net/dev", 16 * 1024);
        self.file.is_some()
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        let Some(text) = self.file.as_mut().and_then(|f| f.read()) else {
            out.net = Default::default();
            return;
        };
        let known = &mut self.known;
        let (rx, tx) = parse::parse_net_dev(text, |name| {
            if let Some((_, physical)) = known.iter().find(|(n, _)| n == name) {
                return *physical;
            }
            // Una interfaz física (Ethernet, Wi-Fi, USB) tiene `device` en sysfs; lo, veth,
            // bridges, docker y túneles no, y contarlos duplicaría el tráfico.
            let physical = Path::new("/sys/class/net")
                .join(name)
                .join("device")
                .exists();
            known.push((name.to_owned(), physical));
            physical
        });
        // Si una interfaz desaparece el total retrocede y RateCalc descarta esa muestra.
        out.net.down_bps = self.rx.update(now, rx);
        out.net.up_bps = self.tx.update(now, tx);
    }
}

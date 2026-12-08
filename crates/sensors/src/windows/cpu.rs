use std::time::Instant;

use atalaya_core::{cpu_usage, CpuTimes, Snapshot, Source, SourceId};

use super::freq::FreqCounters;
use windows_sys::Wdk::System::SystemInformation::NtQuerySystemInformation;
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Power::{
    CallNtPowerInformation, ProcessorInformation, PROCESSOR_POWER_INFORMATION,
};
use windows_sys::Win32::System::Threading::{GetActiveProcessorCount, GetSystemTimes};

fn ft(f: FILETIME) -> u64 {
    (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
}

#[derive(Default)]
pub struct Cpu {
    prev: Option<CpuTimes>,
}

impl Source for Cpu {
    fn id(&self) -> SourceId {
        SourceId::Cpu
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        read_total().is_some()
    }

    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        let cur = read_total();
        out.cpu.usage = match (self.prev, cur) {
            (Some(p), Some(c)) => cpu_usage(p, c),
            _ => None,
        };
        self.prev = cur;
    }
}

fn read_total() -> Option<CpuTimes> {
    let (mut idle, mut kernel, mut user) = (
        FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        },
        FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        },
        FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        },
    );
    // SAFETY: tres FILETIME válidos en la pila.
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    // `kernel` ya incluye el tiempo ocioso.
    let total = ft(kernel) + ft(user);
    Some(CpuTimes {
        busy: total.saturating_sub(ft(idle)),
        total,
    })
}

/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION` (48 bytes en x64). Se declara aquí para no
/// depender de la característica `Win32_System_WindowsProgramming`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcPerf {
    idle: i64,
    kernel: i64,
    user: i64,
    _reserved: [i64; 2],
    _reserved2: u32,
}

const SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: i32 = 8;
const ALL_PROCESSOR_GROUPS: u16 = 0xFFFF;

#[derive(Default)]
pub struct CpuCores {
    perf: Vec<ProcPerf>,
    power: Vec<PROCESSOR_POWER_INFORMATION>,
    freq: Option<FreqCounters>,
    prev: Vec<Option<CpuTimes>>,
    cur: Vec<Option<CpuTimes>>,
}

impl CpuCores {
    fn read_perf(&mut self) -> Option<usize> {
        let mut returned = 0u32;
        // SAFETY: el búfer mide `len * size_of` bytes y vive durante la llamada.
        let status = unsafe {
            NtQuerySystemInformation(
                SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION,
                self.perf.as_mut_ptr().cast(),
                (self.perf.len() * std::mem::size_of::<ProcPerf>()) as u32,
                &mut returned,
            )
        };
        (status >= 0)
            .then(|| (returned as usize / std::mem::size_of::<ProcPerf>()).min(self.perf.len()))
    }
}

impl Source for CpuCores {
    fn id(&self) -> SourceId {
        SourceId::CpuCores
    }

    fn probe(&mut self, snap: &mut Snapshot) -> bool {
        // SAFETY: función sin punteros.
        let n = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) } as usize;
        if n == 0 {
            return false;
        }
        self.perf = vec![ProcPerf::default(); n];
        self.power = vec![unsafe { std::mem::zeroed() }; n];
        self.prev = vec![None; n];
        self.cur = vec![None; n];
        if self.read_perf().unwrap_or(0) == 0 {
            return false;
        }
        // Frecuencia base (nominal) de cada núcleo; la frecuencia actual sale de PDH.
        // SAFETY: el búfer de salida mide exactamente `n` elementos del tipo que espera el nivel.
        let power_ok = unsafe {
            CallNtPowerInformation(
                ProcessorInformation,
                std::ptr::null(),
                0,
                self.power.as_mut_ptr().cast(),
                (self.power.len() * std::mem::size_of::<PROCESSOR_POWER_INFORMATION>()) as u32,
            )
        } >= 0;
        // Sin frecuencia base no se puede convertir el contador: la frecuencia queda en N/D.
        self.freq = if power_ok {
            FreqCounters::open(n)
        } else {
            None
        };
        snap.cpu.cores.clear();
        snap.cpu.cores.resize(n, Default::default());
        true
    }

    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        let got = self.read_perf().unwrap_or(0);
        for (i, slot) in self.cur.iter_mut().enumerate() {
            *slot = (i < got).then(|| {
                let p = self.perf[i];
                // El tiempo de kernel incluye el ocioso.
                let total = (p.kernel + p.user).max(0) as u64;
                CpuTimes {
                    busy: total.saturating_sub(p.idle.max(0) as u64),
                    total,
                }
            });
        }

        let freq_ok = self.freq.as_mut().is_some_and(|f| f.collect());

        for (i, core) in out.cpu.cores.iter_mut().enumerate() {
            core.usage = match (self.prev[i], self.cur[i]) {
                (Some(p), Some(c)) => cpu_usage(p, c),
                _ => None,
            };
            core.freq_mhz = match (&self.freq, freq_ok) {
                (Some(f), true) => f
                    .performance(i)
                    .map(|pct| (f64::from(self.power[i].MaxMhz) * pct / 100.0).round() as u32),
                _ => None,
            };
        }
        std::mem::swap(&mut self.prev, &mut self.cur);
    }
}

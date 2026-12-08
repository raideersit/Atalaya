//! Autodiagnóstico en Windows: CPU y RAM del propio proceso, con la definición del presupuesto
//! (docs/ARQUITECTURA.md §1): CPU en % de **un** núcleo y RAM como **private working set**.
//!
//! SIN PROBAR EN HARDWARE TODAVÍA: se verifica en el equipo con Windows 10.

use std::mem::size_of;
use std::time::Instant;

use atalaya_core::{Snapshot, Source, SourceId, WindowedRate};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

#[derive(Default)]
pub struct SelfStat {
    /// Promedio de las últimas 10 lecturas (~20 s): el tiempo de CPU avanza de a ~15,6 ms.
    cpu: WindowedRate<10>,
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

impl Source for SelfStat {
    fn id(&self) -> SourceId {
        SourceId::SelfStat
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        true
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        // SAFETY: pseudo-handle del proceso actual; no hay que cerrarlo. Las estructuras son POD.
        unsafe {
            let h = GetCurrentProcess();
            let z = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let (mut c, mut e, mut k, mut u) = (z, z, z, z);
            out.self_stat.cpu_pct = if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0 {
                // Unidades de 100 ns: 10 000 000 por segundo = 100 % de un núcleo.
                self.cpu
                    .update(now, ft(k) + ft(u))
                    .map(|per_sec| (per_sec / 100_000.0) as f32)
            } else {
                None
            };
            let mut m: PROCESS_MEMORY_COUNTERS_EX2 = std::mem::zeroed();
            m.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
            out.self_stat.ram_bytes =
                (GetProcessMemoryInfo(h, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, m.cb)
                    != 0)
                    .then_some(m.PrivateWorkingSetSize as u64);
        }
    }

    fn idle(&mut self) {
        self.cpu = WindowedRate::new();
    }
}

//! Autodiagnóstico en Linux: CPU y RAM del propio proceso, con la misma definición del
//! presupuesto (docs/ARQUITECTURA.md §1): CPU en % de **un** núcleo y RAM como **PSS**.
//!
//! Medirse a uno mismo cuesta: leer `smaps_rollup` recorre las páginas del proceso. Por eso la
//! fuente viene apagada y solo corre cuando el usuario enciende su widget, cada 2 s.

use std::time::{Duration, Instant};

use atalaya_core::{Cost, Snapshot, Source, SourceId, WindowedRate};

use super::parse;
use super::sources::ProcFile;

/// Cada cuánto se lee el PSS. Leer `smaps_rollup` recorre las páginas del proceso (~140 µs, unas
/// diez veces lo que cuesta leer `/proc/self/stat`) y la memoria de la app casi no se mueve:
/// la CPU sigue leyéndose en cada muestra, la RAM cada 10 s.
const PSS_EVERY: Duration = Duration::from_secs(10);

/// Ticks de reloj por segundo; en Linux es 100 en todas las arquitecturas usuales. Con 100
/// ticks por segundo, "ticks por segundo" coincide con el % de un núcleo.
const CLK_TCK: f64 = 100.0;

pub(super) struct SelfStat {
    stat: Option<ProcFile>,
    smaps: Option<ProcFile>,
    /// Promedio de las últimas 10 lecturas (~20 s): los ticks avanzan de a 10 ms.
    ticks: WindowedRate<10>,
    last_pss: Option<Instant>,
}

impl SelfStat {
    pub(super) fn new() -> Self {
        Self {
            stat: None,
            smaps: None,
            ticks: WindowedRate::new(),
            last_pss: None,
        }
    }
}

impl Source for SelfStat {
    fn id(&self) -> SourceId {
        SourceId::SelfStat
    }

    fn cost(&self) -> Cost {
        Cost::Medium
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        self.stat = ProcFile::open("/proc/self/stat", 1024);
        self.smaps = ProcFile::open("/proc/self/smaps_rollup", 2048);
        self.stat.is_some()
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        let ticks = self
            .stat
            .as_mut()
            .and_then(|f| f.read())
            .and_then(parse::parse_self_ticks);
        out.self_stat.cpu_pct = ticks
            .and_then(|t| self.ticks.update(now, t))
            .map(|per_sec| (per_sec * 100.0 / CLK_TCK) as f32);
        if self
            .last_pss
            .map_or(true, |t| now.saturating_duration_since(t) >= PSS_EVERY)
        {
            self.last_pss = Some(now);
            out.self_stat.ram_bytes = self
                .smaps
                .as_mut()
                .and_then(|f| f.read())
                .and_then(|s| parse::parse_kb_bytes(s, "Pss:"));
        }
    }

    /// Tras una pausa la referencia vieja no sirve: se vuelve a empezar.
    fn idle(&mut self) {
        self.ticks = WindowedRate::new();
        self.last_pss = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn measures_this_test_process() {
        let mut s = SelfStat::new();
        let mut snap = Snapshot::default();
        assert!(s.probe(&mut snap));
        let t0 = Instant::now();
        s.sample(t0, &mut snap);
        assert_eq!(
            snap.self_stat.cpu_pct, None,
            "la primera lectura no tiene referencia"
        );
        // Gasta CPU de verdad durante ~150 ms.
        let end = Instant::now() + Duration::from_millis(150);
        let mut x = 0u64;
        while Instant::now() < end {
            x = x.wrapping_add(1);
        }
        std::hint::black_box(x);
        s.sample(t0 + Duration::from_millis(200), &mut snap);
        let cpu = snap.self_stat.cpu_pct.expect("hay referencia");
        assert!(cpu > 10.0, "cpu {cpu}");
        let ram = snap.self_stat.ram_bytes.expect("smaps_rollup legible");
        assert!((1 << 20..4 << 30).contains(&ram), "pss {ram}");
    }
}

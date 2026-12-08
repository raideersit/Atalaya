//! Planificador adaptativo: decide qué fuentes tocan en cada despertar (docs/ARQUITECTURA.md §5).
//!
//! Lógica pura, sin hilos ni relojes propios: recibe `Instant` y se prueba sin dormir.

use std::time::{Duration, Instant};

use crate::{Config, Mode, SourceId};

/// Tolerancia para agrupar fuentes que vencen casi a la vez en un solo despertar.
pub const SLACK: Duration = Duration::from_millis(100);

/// Conjunto de fuentes (máscara de bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SourceSet(u32);

impl SourceSet {
    pub const EMPTY: Self = Self(0);

    pub fn all() -> Self {
        let mut s = Self::EMPTY;
        for id in SourceId::ALL {
            s.insert(id);
        }
        s
    }

    pub fn insert(&mut self, id: SourceId) {
        self.0 |= 1 << id.index();
    }

    pub fn contains(&self, id: SourceId) -> bool {
        self.0 & (1 << id.index()) != 0
    }

    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }
}

#[derive(Debug, Clone)]
pub struct Scheduler {
    /// Próximo vencimiento de cada fuente; `None` = aún sin programar.
    next: [Option<Instant>; SourceId::COUNT],
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl Scheduler {
    pub fn new() -> Self {
        Self {
            next: [None; SourceId::COUNT],
        }
    }

    /// Descarta la programación: todo lo activo vence de inmediato en el próximo `take_due`.
    /// Se usa al cambiar de modo o de configuración.
    pub fn reset(&mut self) {
        self.next = [None; SourceId::COUNT];
    }

    /// Devuelve las fuentes de `present` que vencen en `now` y reprograma su siguiente vencimiento.
    pub fn take_due(
        &mut self,
        now: Instant,
        mode: Mode,
        cfg: &Config,
        present: SourceSet,
    ) -> SourceSet {
        let mut due = SourceSet::EMPTY;
        for id in SourceId::ALL {
            let i = id.index();
            let interval = cfg.get(id).interval(mode);
            let Some(interval) = interval.filter(|_| present.contains(id)) else {
                self.next[i] = None;
                continue;
            };
            match self.next[i] {
                Some(t) if t > now + SLACK => {}
                Some(t) => {
                    due.insert(id);
                    // Se avanza sobre la rejilla para que las fuentes de igual intervalo sigan
                    // alineadas; si nos atrasamos, se reancla a `now`.
                    let n = t + interval;
                    self.next[i] = Some(if n <= now { now + interval } else { n });
                }
                None => {
                    due.insert(id);
                    self.next[i] = Some(now + interval);
                }
            }
        }
        due
    }

    /// Próximo despertar necesario. `None` = nada que muestrear (pausa): el hilo duerme sin plazo.
    pub fn next_wakeup(
        &self,
        now: Instant,
        mode: Mode,
        cfg: &Config,
        present: SourceSet,
    ) -> Option<Instant> {
        SourceId::ALL
            .into_iter()
            .filter(|&id| present.contains(id) && cfg.get(id).interval(mode).is_some())
            .map(|id| self.next[id.index()].unwrap_or(now))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    /// Fuentes cuyo intervalo en `mode` cumple `f` (las desactivadas no tienen intervalo).
    fn with_interval(cfg: &Config, mode: Mode, f: impl Fn(Duration) -> bool) -> SourceSet {
        let mut set = SourceSet::EMPTY;
        for id in SourceId::ALL {
            if cfg.get(id).interval(mode).is_some_and(&f) {
                set.insert(id);
            }
        }
        set
    }

    #[test]
    fn everything_enabled_is_due_on_first_call() {
        let mut s = Scheduler::new();
        let now = Instant::now();
        let cfg = Config::default();
        let due = s.take_due(now, Mode::Visible, &cfg, SourceSet::all());
        assert_eq!(due, with_interval(&cfg, Mode::Visible, |_| true));
        assert!(
            !due.contains(SourceId::GameFps),
            "el FPS de juegos viene apagado"
        );
    }

    #[test]
    fn visible_samples_every_second_and_compact_every_five() {
        let cfg = Config::default();
        let t0 = Instant::now();

        let mut s = Scheduler::new();
        s.take_due(t0, Mode::Visible, &cfg, SourceSet::all());
        let due = s.take_due(t0 + secs(1), Mode::Visible, &cfg, SourceSet::all());
        assert!(due.contains(SourceId::Cpu) && due.contains(SourceId::Network));

        let mut s = Scheduler::new();
        s.take_due(t0, Mode::Compact, &cfg, SourceSet::all());
        assert!(s
            .take_due(t0 + secs(1), Mode::Compact, &cfg, SourceSet::all())
            .is_empty());
        assert!(s
            .take_due(t0 + secs(4), Mode::Compact, &cfg, SourceSet::all())
            .is_empty());
        assert!(s
            .take_due(t0 + secs(5), Mode::Compact, &cfg, SourceSet::all())
            .contains(SourceId::Cpu));
    }

    #[test]
    fn compact_skips_sources_that_are_off_in_that_mode() {
        let cfg = Config::default();
        let mut s = Scheduler::new();
        let due = s.take_due(Instant::now(), Mode::Compact, &cfg, SourceSet::all());
        assert!(!due.contains(SourceId::CpuCores));
        assert!(due.contains(SourceId::Cpu));
    }

    #[test]
    fn background_only_keeps_the_minimum() {
        let cfg = Config::default();
        let mut s = Scheduler::new();
        let due = s.take_due(Instant::now(), Mode::Background, &cfg, SourceSet::all());
        assert!(due.contains(SourceId::Cpu) && due.contains(SourceId::Memory));
        assert!(!due.contains(SourceId::Disk) && !due.contains(SourceId::Network));
        assert!(!due.contains(SourceId::CpuCores));
    }

    #[test]
    fn disabled_sources_are_never_due_nor_wake_the_thread() {
        let mut cfg = Config::default();
        for id in SourceId::ALL {
            cfg.get_mut(id).enabled = false;
        }
        let mut s = Scheduler::new();
        let now = Instant::now();
        assert!(s
            .take_due(now, Mode::Visible, &cfg, SourceSet::all())
            .is_empty());
        assert_eq!(
            s.next_wakeup(now, Mode::Visible, &cfg, SourceSet::all()),
            None
        );
    }

    #[test]
    fn absent_sources_are_ignored() {
        let mut s = Scheduler::new();
        let mut present = SourceSet::EMPTY;
        present.insert(SourceId::Memory);
        let due = s.take_due(Instant::now(), Mode::Visible, &Config::default(), present);
        assert!(due.contains(SourceId::Memory) && !due.contains(SourceId::Cpu));
    }

    #[test]
    fn same_interval_sources_wake_together() {
        let cfg = Config::default();
        let t0 = Instant::now();
        let mut s = Scheduler::new();
        s.take_due(t0, Mode::Visible, &cfg, SourceSet::all());
        // Un único despertar por segundo para las fuentes de 1 s; la térmica (2 s) se suma a
        // ese mismo despertar cada dos segundos, y el ping (5 s) cada cinco, sin despertares propios.
        let every_second = with_interval(&cfg, Mode::Visible, |d| d == secs(1));
        let every_two = with_interval(&cfg, Mode::Visible, |d| d <= secs(2));
        assert!(every_second.contains(SourceId::Cpu) && !every_second.contains(SourceId::Thermal));
        assert_eq!(
            s.next_wakeup(t0, Mode::Visible, &cfg, SourceSet::all()),
            Some(t0 + secs(1))
        );
        assert_eq!(
            s.take_due(t0 + secs(1), Mode::Visible, &cfg, SourceSet::all()),
            every_second
        );
        assert_eq!(
            s.next_wakeup(t0 + secs(1), Mode::Visible, &cfg, SourceSet::all()),
            Some(t0 + secs(2))
        );
        assert_eq!(
            s.take_due(t0 + secs(2), Mode::Visible, &cfg, SourceSet::all()),
            every_two
        );
        for t in 3..5 {
            s.take_due(t0 + secs(t), Mode::Visible, &cfg, SourceSet::all());
        }
        assert!(s
            .take_due(t0 + secs(5), Mode::Visible, &cfg, SourceSet::all())
            .contains(SourceId::Ping));
    }

    #[test]
    fn late_wakeup_does_not_burst() {
        let cfg = Config::default();
        let t0 = Instant::now();
        let mut s = Scheduler::new();
        s.take_due(t0, Mode::Visible, &cfg, SourceSet::all());
        // El equipo estuvo suspendido 1 hora: una sola muestra, no 3600.
        let t = t0 + secs(3600);
        assert!(s
            .take_due(t, Mode::Visible, &cfg, SourceSet::all())
            .contains(SourceId::Cpu));
        assert_eq!(
            s.next_wakeup(t, Mode::Visible, &cfg, SourceSet::all()),
            Some(t + secs(1))
        );
    }

    #[test]
    fn reset_makes_everything_due_again() {
        let cfg = Config::default();
        let now = Instant::now();
        let mut s = Scheduler::new();
        s.take_due(now, Mode::Visible, &cfg, SourceSet::all());
        s.reset();
        assert!(s
            .take_due(now, Mode::Compact, &cfg, SourceSet::all())
            .contains(SourceId::Cpu));
    }
}

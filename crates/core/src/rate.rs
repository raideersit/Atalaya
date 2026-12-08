//! Cálculo de tasas a partir de contadores acumulativos.
//!
//! Siempre se divide por el tiempo monotónico real entre lecturas, así que cambiar de modo o de
//! intervalo no distorsiona los valores (docs/ARQUITECTURA.md §4.2).

use std::time::{Duration, Instant};

/// Si pasa más tiempo que esto entre dos lecturas (pausa, segundo plano largo), el promedio ya no
/// representa "ahora": se descarta y la lectura solo sirve de nueva referencia.
pub const MAX_GAP: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Default)]
pub struct RateCalc {
    prev: Option<(Instant, u64)>,
}

impl RateCalc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registra el contador y devuelve unidades por segundo desde la lectura anterior.
    /// `None` en la primera lectura, si el contador retrocedió (reinicio o interfaz que
    /// desapareció) o si pasó demasiado tiempo.
    pub fn update(&mut self, now: Instant, counter: u64) -> Option<f64> {
        let prev = self.prev.replace((now, counter));
        let (t0, c0) = prev?;
        let dt = now.checked_duration_since(t0)?;
        if dt.is_zero() || dt > MAX_GAP || counter < c0 {
            return None;
        }
        Some((counter - c0) as f64 / dt.as_secs_f64())
    }
}

/// Tasa promediada sobre las últimas `N` lecturas de un contador acumulativo.
///
/// Sirve para contadores de baja resolución: el tiempo de CPU de un proceso avanza en pasos de
/// 10 ms (Linux) o ~15,6 ms (Windows), así que entre dos lecturas de 2 s casi siempre vale 0 o un
/// salto grande. Promediando sobre ~20 s la cifra converge a la real (docs/FASE5.md).
#[derive(Debug, Clone, Default)]
pub struct WindowedRate<const N: usize> {
    samples: std::collections::VecDeque<(Instant, u64)>,
}

impl<const N: usize> WindowedRate<N> {
    pub fn new() -> Self {
        Self {
            samples: std::collections::VecDeque::with_capacity(N),
        }
    }

    /// Registra el contador y devuelve unidades por segundo entre la lectura más antigua de la
    /// ventana y esta. `None` con una sola lectura. Si el contador retrocede o pasa demasiado
    /// tiempo (pausa, segundo plano largo), empieza de nuevo.
    pub fn update(&mut self, now: Instant, counter: u64) -> Option<f64> {
        if let Some(&(t, c)) = self.samples.back() {
            if counter < c || now.saturating_duration_since(t) > MAX_GAP {
                self.samples.clear();
            }
        }
        if self.samples.len() == N {
            self.samples.pop_front();
        }
        self.samples.push_back((now, counter));
        let &(t0, c0) = self.samples.front()?;
        let dt = now.saturating_duration_since(t0);
        (self.samples.len() > 1 && !dt.is_zero()).then(|| (counter - c0) as f64 / dt.as_secs_f64())
    }
}

/// Tiempos acumulados de CPU en una unidad cualquiera (jiffies, 100 ns...).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

/// Uso de CPU en % entre dos lecturas. `None` si no pasó tiempo medible o el contador retrocedió.
pub fn cpu_usage(prev: CpuTimes, cur: CpuTimes) -> Option<f32> {
    let dt = cur.total.checked_sub(prev.total).filter(|&d| d > 0)?;
    let db = cur.busy.saturating_sub(prev.busy).min(dt);
    Some((db as f64 / dt as f64 * 100.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_needs_two_samples() {
        let mut r = RateCalc::new();
        let t = Instant::now();
        assert_eq!(r.update(t, 100), None);
        assert_eq!(r.update(t + Duration::from_secs(2), 300), Some(100.0));
    }

    #[test]
    fn rate_uses_real_elapsed_time() {
        let mut r = RateCalc::new();
        let t = Instant::now();
        r.update(t, 0);
        // Mismo contador, intervalos distintos: la tasa depende del tiempo real.
        assert_eq!(r.update(t + Duration::from_millis(500), 1000), Some(2000.0));
        assert_eq!(
            r.update(t + Duration::from_millis(1500), 2000),
            Some(1000.0)
        );
    }

    #[test]
    fn counter_reset_gives_none_then_recovers() {
        let mut r = RateCalc::new();
        let t = Instant::now();
        r.update(t, 1000);
        assert_eq!(r.update(t + Duration::from_secs(1), 10), None);
        assert_eq!(r.update(t + Duration::from_secs(2), 110), Some(100.0));
    }

    #[test]
    fn long_gap_is_discarded() {
        let mut r = RateCalc::new();
        let t = Instant::now();
        r.update(t, 0);
        assert_eq!(r.update(t + Duration::from_secs(300), 1_000_000), None);
        assert_eq!(
            r.update(t + Duration::from_secs(301), 1_000_100),
            Some(100.0)
        );
    }

    #[test]
    fn cpu_usage_percent() {
        let a = CpuTimes {
            busy: 100,
            total: 1000,
        };
        let b = CpuTimes {
            busy: 150,
            total: 1100,
        };
        assert_eq!(cpu_usage(a, b), Some(50.0));
    }

    #[test]
    fn cpu_usage_handles_no_progress_and_overshoot() {
        let a = CpuTimes {
            busy: 100,
            total: 1000,
        };
        assert_eq!(cpu_usage(a, a), None);
        assert_eq!(
            cpu_usage(
                a,
                CpuTimes {
                    busy: 100,
                    total: 900
                }
            ),
            None
        );
        // busy no puede superar al total del intervalo.
        assert_eq!(
            cpu_usage(
                a,
                CpuTimes {
                    busy: 400,
                    total: 1100
                }
            ),
            Some(100.0)
        );
    }

    #[test]
    fn windowed_rate_averages_out_coarse_counters() {
        let mut w: WindowedRate<4> = WindowedRate::new();
        let t0 = Instant::now();
        // Un contador que avanza de a 10 en pasos irregulares: 0,0,10,0,... = 2,5 por segundo
        // de media, aunque cada intervalo de 2 s vea 0 o 10.
        assert_eq!(w.update(t0, 0), None);
        assert_eq!(w.update(t0 + Duration::from_secs(2), 0), Some(0.0));
        assert_eq!(w.update(t0 + Duration::from_secs(4), 10), Some(2.5));
        assert_eq!(w.update(t0 + Duration::from_secs(6), 10), Some(10.0 / 6.0));
        // Con la ventana llena (4 lecturas) cada nueva lectura descarta la más antigua.
        assert_eq!(w.update(t0 + Duration::from_secs(8), 20), Some(20.0 / 6.0));
        assert_eq!(w.update(t0 + Duration::from_secs(10), 20), Some(10.0 / 6.0));
    }

    #[test]
    fn windowed_rate_restarts_after_gap_or_reset() {
        let mut w: WindowedRate<4> = WindowedRate::new();
        let t0 = Instant::now();
        w.update(t0, 100);
        w.update(t0 + Duration::from_secs(2), 120);
        assert_eq!(
            w.update(t0 + Duration::from_secs(4), 5),
            None,
            "el contador retrocedió"
        );
        assert_eq!(w.update(t0 + Duration::from_secs(6), 25), Some(10.0));
        assert_eq!(
            w.update(t0 + Duration::from_secs(600), 30),
            None,
            "pausa larga"
        );
    }
}

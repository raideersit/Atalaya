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
}

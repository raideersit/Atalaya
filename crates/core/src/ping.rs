//! Estadísticas de ping sin código de red (docs/ARQUITECTURA.md §5.3). Los adaptadores de cada
//! sistema envían y reciben; aquí solo se acumulan resultados y se calculan las cifras.

use std::time::Duration;

use crate::RingBuffer;

/// Una respuesta que tarda más que esto cuenta como perdida.
pub const PING_TIMEOUT: Duration = Duration::from_secs(2);

/// Envíos que se consideran para pérdida y jitter: 60 × 5 s = 5 minutos.
pub const PING_WINDOW: usize = 60;

/// Resultados de los últimos envíos a un host. Un envío perdido se guarda como `NaN`.
#[derive(Debug, Clone, Default)]
pub struct PingWindow {
    results: RingBuffer<f32, PING_WINDOW>,
}

impl PingWindow {
    /// Respuesta recibida con ese tiempo de ida y vuelta. Si supera el plazo, cuenta como perdida.
    pub fn reply(&mut self, rtt_ms: f32) {
        if rtt_ms.is_finite() && rtt_ms >= 0.0 && rtt_ms <= PING_TIMEOUT.as_secs_f32() * 1000.0 {
            self.results.push(rtt_ms);
        } else {
            self.lost();
        }
    }

    pub fn lost(&mut self) {
        self.results.push(f32::NAN);
    }

    /// Olvida todo (por ejemplo, tras una suspensión del equipo: esos envíos no son pérdidas de
    /// la red).
    pub fn clear(&mut self) {
        self.results = RingBuffer::new();
    }

    /// Latencia del último envío. `None` si se perdió: mostrar una latencia vieja engañaría.
    pub fn latency_ms(&self) -> Option<f32> {
        self.results.latest().filter(|v| !v.is_nan())
    }

    /// Media de la diferencia absoluta entre respuestas consecutivas (sin pérdida entre medio).
    pub fn jitter_ms(&self) -> Option<f32> {
        let mut prev = f32::NAN;
        let (mut sum, mut n) = (0.0f32, 0u32);
        for v in self.results.iter() {
            if !v.is_nan() && !prev.is_nan() {
                sum += (v - prev).abs();
                n += 1;
            }
            prev = v;
        }
        (n > 0).then(|| sum / n as f32)
    }

    /// % de envíos sin respuesta en la ventana.
    pub fn loss_pct(&self) -> Option<f32> {
        let total = self.results.len();
        if total == 0 {
            return None;
        }
        let lost = self.results.iter().filter(|v| v.is_nan()).count();
        Some(lost as f32 / total as f32 * 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_window_is_nd() {
        let w = PingWindow::default();
        assert_eq!(
            (w.latency_ms(), w.jitter_ms(), w.loss_pct()),
            (None, None, None)
        );
    }

    #[test]
    fn latency_jitter_and_loss() {
        let mut w = PingWindow::default();
        w.reply(10.0);
        w.reply(14.0);
        w.lost();
        w.reply(12.0);
        w.reply(11.0);
        assert_eq!(w.latency_ms(), Some(11.0));
        // Pares consecutivos válidos: (10,14) y (12,11) → (4 + 1) / 2.
        assert_eq!(w.jitter_ms(), Some(2.5));
        assert_eq!(w.loss_pct(), Some(20.0));
    }

    #[test]
    fn last_lost_hides_latency() {
        let mut w = PingWindow::default();
        w.reply(10.0);
        w.lost();
        assert_eq!(w.latency_ms(), None);
        assert_eq!(w.loss_pct(), Some(50.0));
    }

    #[test]
    fn late_or_bogus_reply_counts_as_lost() {
        let mut w = PingWindow::default();
        w.reply(2500.0);
        w.reply(-1.0);
        assert_eq!(w.loss_pct(), Some(100.0));
    }

    #[test]
    fn window_forgets_old_results() {
        let mut w = PingWindow::default();
        w.lost();
        for _ in 0..PING_WINDOW {
            w.reply(5.0);
        }
        assert_eq!(w.loss_pct(), Some(0.0));
        w.clear();
        assert_eq!(w.loss_pct(), None);
    }
}

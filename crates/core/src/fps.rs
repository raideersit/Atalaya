//! FPS de la propia interfaz. La app llama a `FrameCounter::tick()` por cada cuadro que dibuja
//! de verdad; la fuente que devuelve `source()` convierte el contador en cuadros por segundo.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::{Snapshot, Source, SourceId, MAX_GAP};

/// Contador de cuadros compartido entre el hilo de la interfaz y el recolector.
#[derive(Debug, Clone, Default)]
pub struct FrameCounter(Arc<AtomicU64>);

impl FrameCounter {
    pub fn tick(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    pub fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    /// Fuente `AppFps` que lee este contador.
    pub fn source(&self) -> Box<dyn Source> {
        Box::new(AppFps {
            frames: self.clone(),
            prev: None,
        })
    }
}

struct AppFps {
    frames: FrameCounter,
    prev: Option<(Instant, u64)>,
}

impl Source for AppFps {
    fn id(&self) -> SourceId {
        SourceId::AppFps
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        true
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        let n = self.frames.get();
        out.fps.app = match self.prev {
            Some((t, p)) => {
                let dt = now.saturating_duration_since(t);
                (dt > std::time::Duration::ZERO && dt <= MAX_GAP && n >= p)
                    .then(|| (n - p) as f32 / dt.as_secs_f32())
            }
            None => None,
        };
        self.prev = Some((now, n));
    }

    /// Tras una pausa se vuelve a empezar: promediar sobre el tiempo oculto no tiene sentido.
    fn idle(&mut self) {
        self.prev = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn counts_frames_per_second() {
        let c = FrameCounter::default();
        let mut src = c.source();
        let mut s = Snapshot::default();
        let t0 = Instant::now();
        src.sample(t0, &mut s);
        assert_eq!(s.fps.app, None, "la primera muestra no tiene referencia");
        for _ in 0..10 {
            c.tick();
        }
        src.sample(t0 + Duration::from_secs(2), &mut s);
        assert_eq!(s.fps.app, Some(5.0));
        src.sample(t0 + Duration::from_secs(3), &mut s);
        assert_eq!(
            s.fps.app,
            Some(0.0),
            "sin redibujos, 0 FPS es el dato correcto"
        );
    }

    #[test]
    fn idle_restarts_the_average() {
        let c = FrameCounter::default();
        let mut src = c.source();
        let mut s = Snapshot::default();
        let t0 = Instant::now();
        src.sample(t0, &mut s);
        src.idle();
        c.tick();
        src.sample(t0 + Duration::from_secs(1), &mut s);
        assert_eq!(s.fps.app, None);
    }
}

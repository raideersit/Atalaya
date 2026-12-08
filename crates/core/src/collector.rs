//! Hilo recolector único (docs/ARQUITECTURA.md §5.1).
//!
//! Un solo hilo duerme hasta el próximo vencimiento (o hasta un comando de control), muestrea
//! solo las fuentes que tocan y publica el resultado. Con todas las fuentes apagadas o en pausa
//! duerme sin plazo: cero trabajo.

use std::io;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Instant;

use crate::{Config, History, Mode, Scheduler, Snapshot, Source, SourceId, SourceSet};

/// Estado compartido con la interfaz.
#[derive(Debug, Default)]
pub struct State {
    pub snapshot: Snapshot,
    pub history: History,
    /// Fuentes que existen en este equipo (el resto queda en N/D).
    pub present: SourceSet,
}

enum Command {
    SetMode(Mode),
    SetConfig(Box<Config>),
    Stop,
}

pub struct Collector {
    tx: Sender<Command>,
    state: Arc<Mutex<State>>,
    handle: Option<JoinHandle<()>>,
}

impl Collector {
    /// Arranca el hilo. `on_update` se llama (desde el hilo recolector) tras cada publicación,
    /// salvo en segundo plano, donde la interfaz no debe despertarse. Recibe el estado recién
    /// publicado, con su historial, **mientras se mantiene el candado**: debe ser barata y no
    /// llamar de vuelta al recolector (por ejemplo, preparar los textos y los gráficos y enviarlos
    /// con `slint::invoke_from_event_loop`).
    pub fn start(
        sources: Vec<Box<dyn Source>>,
        config: Config,
        mode: Mode,
        on_update: impl Fn(&State) + Send + 'static,
    ) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(State::default()));
        let shared = Arc::clone(&state);
        let handle = std::thread::Builder::new()
            .name("atalaya-collector".into())
            .spawn(move || run(sources, config, mode, rx, shared, on_update))?;
        Ok(Self {
            tx,
            state,
            handle: Some(handle),
        })
    }

    pub fn set_mode(&self, mode: Mode) {
        let _ = self.tx.send(Command::SetMode(mode));
    }

    pub fn set_config(&self, config: Config) {
        let _ = self.tx.send(Command::SetConfig(Box::new(config)));
    }

    /// Acceso de lectura al estado. El candado se mantiene solo mientras dura `f`.
    pub fn read<R>(&self, f: impl FnOnce(&State) -> R) -> R {
        f(&lock(&self.state))
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn lock(m: &Mutex<State>) -> MutexGuard<'_, State> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Avisa a las fuentes que dejan de consultarse en `mode` para que liberen lo caro (un proceso,
/// por ejemplo). Se llama tras cada cambio de modo o de configuración; `idle()` es idempotente.
fn idle_unscheduled(sources: &mut [Box<dyn Source>], config: &Config, mode: Mode) {
    for s in sources.iter_mut() {
        if config.get(s.id()).interval(mode).is_none() {
            s.idle();
        }
    }
}

fn run(
    mut sources: Vec<Box<dyn Source>>,
    mut config: Config,
    mut mode: Mode,
    rx: mpsc::Receiver<Command>,
    shared: Arc<Mutex<State>>,
    on_update: impl Fn(&State),
) {
    // Copia de trabajo: las fuentes escriben aquí y solo se publica bajo candado la copia final.
    let mut work = Snapshot::default();
    let mut present = SourceSet::EMPTY;
    sources.retain_mut(|s| {
        let ok = s.probe(&mut work);
        if ok {
            present.insert(s.id());
        }
        ok
    });
    {
        let mut st = lock(&shared);
        st.snapshot.clone_from(&work);
        st.present = present;
    }

    let mut sched = Scheduler::new();
    loop {
        let now = Instant::now();
        let due = sched.take_due(now, mode, &config, present);
        if !due.is_empty() {
            for s in sources.iter_mut().filter(|s| due.contains(s.id())) {
                s.sample(now, &mut work);
            }
            let mut st = lock(&shared);
            st.snapshot.clone_from(&work);
            st.history.record(due, &work);
            if mode != Mode::Background {
                on_update(&st);
            }
            drop(st);
        }

        let cmd = match sched.next_wakeup(Instant::now(), mode, &config, present) {
            Some(t) => match rx.recv_timeout(t.saturating_duration_since(Instant::now())) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            // Nada que muestrear: dormir hasta que llegue un comando.
            None => match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            },
        };
        match cmd {
            Some(Command::SetMode(m)) => {
                mode = m;
                sched.reset();
                idle_unscheduled(&mut sources, &config, mode);
            }
            Some(Command::SetConfig(c)) => {
                config = *c;
                // Lo que quedó desactivado vuelve a N/D en vez de mostrar un valor viejo.
                for id in SourceId::ALL {
                    if !config.get(id).enabled {
                        work.clear(id);
                    }
                }
                sched.reset();
                idle_unscheduled(&mut sources, &config, mode);
                let mut st = lock(&shared);
                st.snapshot.clone_from(&work);
            }
            Some(Command::Stop) => break,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    /// Fuente de prueba: cuenta cuántas veces se muestrea y escribe el contador en `cpu.usage`.
    struct Fake {
        calls: Arc<AtomicUsize>,
        present: bool,
        idles: Arc<AtomicUsize>,
    }

    impl Source for Fake {
        fn id(&self) -> SourceId {
            SourceId::Cpu
        }
        fn probe(&mut self, _: &mut Snapshot) -> bool {
            self.present
        }
        fn sample(&mut self, _: Instant, out: &mut Snapshot) {
            let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            out.cpu.usage = Some(n as f32);
        }
        fn idle(&mut self) {
            self.idles.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn fast_config() -> Config {
        let mut c = Config::default();
        for id in SourceId::ALL {
            c.get_mut(id).enabled = id == SourceId::Cpu;
        }
        c.get_mut(SourceId::Cpu).visible = Some(Duration::from_millis(500));
        c
    }

    fn wait_for(cond: impl Fn() -> bool) {
        for _ in 0..200 {
            if cond() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("tiempo de espera agotado");
    }

    #[test]
    fn samples_publishes_and_notifies() {
        let calls = Arc::new(AtomicUsize::new(0));
        let notified = Arc::new(AtomicUsize::new(0));
        let n2 = Arc::clone(&notified);
        let c = Collector::start(
            vec![Box::new(Fake {
                calls: Arc::clone(&calls),
                present: true,
                idles: Arc::default(),
            })],
            fast_config(),
            Mode::Visible,
            move |_| {
                n2.fetch_add(1, Ordering::SeqCst);
            },
        )
        .unwrap();
        wait_for(|| notified.load(Ordering::SeqCst) >= 1);
        assert_eq!(c.read(|s| s.snapshot.cpu.usage), Some(1.0));
        assert_eq!(c.read(|s| s.history.cpu.len()), 1);
        assert!(c.read(|s| s.present.contains(SourceId::Cpu)));
    }

    #[test]
    fn absent_source_stays_unqueried() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Collector::start(
            vec![Box::new(Fake {
                calls: Arc::clone(&calls),
                present: false,
                idles: Arc::default(),
            })],
            fast_config(),
            Mode::Visible,
            |_| {},
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(c.read(|s| s.snapshot.cpu.usage), None);
    }

    #[test]
    fn background_without_intervals_is_a_full_pause() {
        let calls = Arc::new(AtomicUsize::new(0));
        let mut cfg = fast_config();
        cfg.get_mut(SourceId::Cpu).background = None;
        let c = Collector::start(
            vec![Box::new(Fake {
                calls: Arc::clone(&calls),
                present: true,
                idles: Arc::default(),
            })],
            cfg,
            Mode::Visible,
            |_| {},
        )
        .unwrap();
        wait_for(|| calls.load(Ordering::SeqCst) >= 1);
        c.set_mode(Mode::Background);
        std::thread::sleep(Duration::from_millis(100));
        let n = calls.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            n,
            "en pausa no debe muestrear"
        );
        // Al volver a mostrarse, muestrea de inmediato.
        c.set_mode(Mode::Visible);
        wait_for(|| calls.load(Ordering::SeqCst) > n);
    }

    #[test]
    fn disabling_a_source_clears_it_to_nd() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = Collector::start(
            vec![Box::new(Fake {
                calls: Arc::clone(&calls),
                present: true,
                idles: Arc::default(),
            })],
            fast_config(),
            Mode::Visible,
            |_| {},
        )
        .unwrap();
        wait_for(|| c.read(|s| s.snapshot.cpu.usage.is_some()));
        let mut cfg = fast_config();
        cfg.get_mut(SourceId::Cpu).enabled = false;
        c.set_config(cfg);
        wait_for(|| c.read(|s| s.snapshot.cpu.usage.is_none()));
        let n = calls.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(calls.load(Ordering::SeqCst), n);
    }

    #[test]
    fn idle_is_called_when_a_source_stops_being_scheduled() {
        let idles = Arc::new(AtomicUsize::new(0));
        let mut cfg = fast_config();
        cfg.get_mut(SourceId::Cpu).background = None;
        let c = Collector::start(
            vec![Box::new(Fake {
                calls: Arc::default(),
                present: true,
                idles: Arc::clone(&idles),
            })],
            cfg.clone(),
            Mode::Visible,
            |_| {},
        )
        .unwrap();
        // Pasa a segundo plano, donde la fuente no tiene intervalo.
        c.set_mode(Mode::Background);
        wait_for(|| idles.load(Ordering::SeqCst) == 1);
        // Volver a visible no la duerme; desactivarla sí.
        c.set_mode(Mode::Visible);
        cfg.get_mut(SourceId::Cpu).enabled = false;
        c.set_config(cfg);
        wait_for(|| idles.load(Ordering::SeqCst) == 2);
    }
}

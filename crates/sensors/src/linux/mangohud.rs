//! FPS de un juego en Linux leyendo el registro en vivo de MangoHud. Módulo opcional,
//! desactivado por defecto: apagado no lee nada.
//!
//! No hay una API universal: MangoHud se inyecta en el juego (capa de Vulkan / precarga de
//! OpenGL) y es el único que ve sus cuadros. Atalaya no lanza nada; solo lee el CSV que MangoHud
//! escribe en `$XDG_RUNTIME_DIR/atalaya-mangohud` (tmpfs: memoria, no disco). El juego debe
//! lanzarse con MangoHud y la configuración de `setup_hint()`.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use atalaya_core::{Snapshot, Source, SourceId};

use crate::fps_parse::{mangohud_game_name, MangoCsv};

/// Sin filas nuevas durante este tiempo, el juego se considera cerrado.
const STALE: Duration = Duration::from_secs(3);
/// Cada cuánto se busca un registro nuevo cuando no se está siguiendo ninguno.
const RESCAN: Duration = Duration::from_secs(2);

pub(super) fn log_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        // SAFETY: getuid no falla.
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })));
    base.join("atalaya-mangohud")
}

/// Línea de configuración de MangoHud que deja el registro donde Atalaya lo lee.
pub fn setup_hint() -> String {
    format!(
        "MANGOHUD_CONFIG=\"autostart_log=1,log_interval=500,output_folder={}\" mangohud <juego>",
        log_dir().display()
    )
}

struct Tail {
    file: File,
    offset: u64,
    name: String,
}

pub(super) struct MangoHud {
    dir: PathBuf,
    tail: Option<Tail>,
    csv: MangoCsv,
    buf: Vec<u8>,
    last_rows: Option<Instant>,
    last_scan: Option<Instant>,
}

impl MangoHud {
    pub(super) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            tail: None,
            csv: MangoCsv::default(),
            buf: Vec::new(),
            last_rows: None,
            last_scan: None,
        }
    }

    /// El CSV más reciente que siga creciendo (modificado hace menos de `STALE`).
    fn newest_log(&self) -> Option<(PathBuf, String)> {
        let now = SystemTime::now();
        std::fs::read_dir(&self.dir)
            .ok()?
            .filter_map(|e| {
                let e = e.ok()?;
                let name = e.file_name().into_string().ok()?;
                let game = mangohud_game_name(&name)?.to_owned();
                let modified = e.metadata().ok()?.modified().ok()?;
                let age = now.duration_since(modified).unwrap_or_default();
                (age <= STALE).then_some((modified, e.path(), game))
            })
            .max_by_key(|(m, _, _)| *m)
            .map(|(_, p, g)| (p, g))
    }
}

impl Source for MangoHud {
    fn id(&self) -> SourceId {
        SourceId::GameFps
    }

    /// Siempre existe: que haya un juego con MangoHud se ve al muestrear. No crea nada aquí,
    /// porque el módulo viene apagado.
    fn probe(&mut self, _: &mut Snapshot) -> bool {
        true
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        if self.buf.is_empty() {
            self.buf = vec![0; 16 * 1024];
            // La carpeta vive en tmpfs: crearla no escribe en disco.
            let _ = std::fs::create_dir_all(&self.dir);
        }
        if self.tail.is_none()
            && self
                .last_scan
                .map_or(true, |t| now.saturating_duration_since(t) >= RESCAN)
        {
            self.last_scan = Some(now);
            if let Some((path, name)) = self.newest_log() {
                if let Ok(file) = File::open(path) {
                    self.tail = Some(Tail {
                        file,
                        offset: 0,
                        name,
                    });
                    self.csv = MangoCsv::default();
                    self.last_rows = Some(now);
                }
            }
        }

        let mut fps = None;
        if let Some(t) = &mut self.tail {
            // Lee lo nuevo desde la última posición (tope por muestra, por si acaso).
            for _ in 0..16 {
                match t.file.read_at(&mut self.buf, t.offset) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        self.csv.feed(&self.buf[..n]);
                        t.offset += n as u64;
                    }
                }
            }
            fps = self.csv.take();
            if fps.is_some() {
                self.last_rows = Some(now);
            } else if self
                .last_rows
                .is_some_and(|t| now.saturating_duration_since(t) > STALE)
            {
                self.tail = None; // el juego terminó o dejó de registrar
            }
        }

        out.fps.game = fps;
        let name = self
            .tail
            .as_ref()
            .filter(|_| fps.is_some())
            .map(|t| t.name.as_str());
        if out.fps.game_name.as_deref() != name {
            out.fps.game_name = name.map(str::to_owned);
        }
    }

    fn idle(&mut self) {
        self.tail = None;
        self.last_scan = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::testfs::FakeFs;

    #[test]
    fn follows_a_growing_log_and_drops_it_when_stale() {
        let fs = FakeFs::new("mangohud");
        let dir = fs.root().join("atalaya-mangohud");
        let mut m = MangoHud::new(dir.clone());
        let mut s = Snapshot::default();
        assert!(m.probe(&mut s));
        let t0 = Instant::now();
        m.sample(t0, &mut s);
        assert_eq!(s.fps.game, None, "sin juego, N/D");

        let log = dir.join("mygame_2026-12-07_21-32-58.csv");
        std::fs::write(&log, include_str!("../../testdata/mangohud-0.8.2.csv")).unwrap();
        m.sample(t0 + RESCAN, &mut s);
        let fps = s.fps.game.expect("lee el registro");
        assert!((55.0..65.0).contains(&fps));
        assert_eq!(s.fps.game_name.as_deref(), Some("mygame"));

        // Crece con nuevas filas.
        let mut more = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        use std::io::Write;
        writeln!(more, "120.0,8.3,1,1,1,1,1,1,1,1,1,1,1,0,1,1").unwrap();
        m.sample(t0 + RESCAN + Duration::from_secs(1), &mut s);
        assert_eq!(s.fps.game, Some(120.0));

        // Deja de crecer: se suelta tras STALE.
        m.sample(t0 + RESCAN + Duration::from_secs(5), &mut s);
        assert_eq!((s.fps.game, s.fps.game_name.as_deref()), (None, None));
    }
}

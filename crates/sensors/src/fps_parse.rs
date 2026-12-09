//! Lectura incremental de los CSV de MangoHud (Linux) y PresentMon (Windows), sin E/S: se
//! alimentan con bytes y se prueban en cualquier sistema.
#![cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
// Cada sistema usa solo su mitad: MangoHud en Linux, PresentMon en Windows.

/// Separa líneas completas de un flujo de bytes y guarda la última si llegó cortada.
#[derive(Debug, Default)]
pub struct Lines {
    partial: Vec<u8>,
}

impl Lines {
    pub fn feed(&mut self, mut chunk: &[u8], mut f: impl FnMut(&str)) {
        while let Some(i) = chunk.iter().position(|&b| b == b'\n') {
            let line = if self.partial.is_empty() {
                &chunk[..i]
            } else {
                self.partial.extend_from_slice(&chunk[..i]);
                &self.partial[..]
            };
            if let Ok(s) = std::str::from_utf8(line) {
                f(s.trim_end_matches('\r'));
            }
            self.partial.clear();
            chunk = &chunk[i + 1..];
        }
        // Una línea sin terminar se completa en la próxima lectura (con tope, por si acaso).
        if self.partial.len() + chunk.len() <= 64 * 1024 {
            self.partial.extend_from_slice(chunk);
        } else {
            self.partial.clear();
        }
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
/// Nombre del programa a partir del archivo de MangoHud: `vkcube_2026-12-07_21-32-58.csv` →
/// `vkcube`. `None` para el resumen (`*_summary.csv`) y otros archivos.
pub fn mangohud_game_name(file: &str) -> Option<&str> {
    let stem = file.strip_suffix(".csv")?;
    if stem.ends_with("_summary") || stem.len() <= 20 {
        return None;
    }
    // El corte es por bytes: si cae en medio de un carácter de varios bytes (ñ, á…), el archivo no
    // es un registro de MangoHud. Con `split_at` directo, un archivo así cerraría la app (pánico).
    let cut = stem.len() - 20;
    if !stem.is_char_boundary(cut) {
        return None;
    }
    let (name, date) = stem.split_at(cut);
    let d = date.as_bytes();
    let shape = d[0] == b'_' && d[5] == b'-' && d[8] == b'-' && d[11] == b'_';
    (shape && !name.is_empty()).then_some(name)
}

/// CSV de MangoHud: unas líneas de sistema, la cabecera (`fps,frametime,…`) y una fila por
/// intervalo de registro con los FPS de ese momento.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Default)]
pub struct MangoCsv {
    lines: Lines,
    fps_col: Option<usize>,
    sum: f64,
    rows: u32,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
impl MangoCsv {
    pub fn feed(&mut self, chunk: &[u8]) {
        let (fps_col, sum, rows) = (&mut self.fps_col, &mut self.sum, &mut self.rows);
        self.lines.feed(chunk, |line| match *fps_col {
            None => {
                if line.starts_with("fps,") {
                    *fps_col = line.split(',').position(|c| c == "fps");
                }
            }
            Some(col) => {
                if let Some(v) = line.split(',').nth(col).and_then(|v| v.parse::<f64>().ok()) {
                    if v.is_finite() && v >= 0.0 {
                        *sum += v;
                        *rows += 1;
                    }
                }
            }
        });
    }

    /// FPS medio de las filas leídas desde la última llamada.
    pub fn take(&mut self) -> Option<f32> {
        let r = (self.rows > 0).then(|| (self.sum / self.rows as f64) as f32);
        self.sum = 0.0;
        self.rows = 0;
        r
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
/// Procesos que no son juegos aunque presenten cuadros.
const NOT_GAMES: [&str; 3] = ["dwm.exe", "explorer.exe", "atalaya.exe"];

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug)]
struct ProcFrames {
    pid: u32,
    name: String,
    frames: u32,
    ms: f64,
}

/// CSV de PresentMon (`--v1_metrics`): una fila por cuadro presentado, de todos los procesos.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Default)]
pub struct PresentMonCsv {
    lines: Lines,
    cols: Option<(usize, usize, usize)>, // Application, ProcessID, MsBetweenPresents
    procs: Vec<ProcFrames>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl PresentMonCsv {
    pub fn feed(&mut self, chunk: &[u8]) {
        let (cols, procs) = (&mut self.cols, &mut self.procs);
        self.lines.feed(chunk, |line| {
            let Some((app, pid, ms)) = *cols else {
                let names: Vec<&str> = line.split(',').collect();
                let find = |n: &str| names.iter().position(|c| *c == n);
                if let (Some(a), Some(p), Some(m)) = (
                    find("Application"),
                    find("ProcessID"),
                    find("MsBetweenPresents"),
                ) {
                    *cols = Some((a, p, m));
                }
                return;
            };
            let f: Vec<&str> = line.split(',').collect();
            let (Some(name), Some(Ok(pid)), Some(Ok(ms))) = (
                f.get(app),
                f.get(pid).map(|v| v.parse::<u32>()),
                f.get(ms).map(|v| v.parse::<f64>()),
            ) else {
                return;
            };
            if !(ms.is_finite() && ms > 0.0) {
                return;
            }
            match procs.iter_mut().find(|p| p.pid == pid) {
                Some(p) => {
                    p.frames += 1;
                    p.ms += ms;
                }
                None => procs.push(ProcFrames {
                    pid,
                    name: (*name).to_owned(),
                    frames: 1,
                    ms,
                }),
            }
        });
    }

    /// FPS y nombre del proceso en primer plano; si no presentó cuadros (por ejemplo, el usuario
    /// mira Atalaya), el proceso que más cuadros presentó, salvo los que no son juegos.
    pub fn take(&mut self, foreground: Option<u32>) -> Option<(f32, String)> {
        let pick = foreground
            .and_then(|fg| self.procs.iter().position(|p| p.pid == fg))
            .or_else(|| {
                self.procs
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| !NOT_GAMES.iter().any(|n| p.name.eq_ignore_ascii_case(n)))
                    .max_by_key(|(_, p)| p.frames)
                    .map(|(i, _)| i)
            });
        let r = pick.map(|i| {
            let p = &self.procs[i];
            ((1000.0 * p.frames as f64 / p.ms) as f32, p.name.clone())
        });
        self.procs.clear();
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_join_partial_chunks() {
        let mut l = Lines::default();
        let mut got = Vec::new();
        l.feed(b"ab", |s| got.push(s.to_owned()));
        l.feed(b"c\r\nde\nf", |s| got.push(s.to_owned()));
        l.feed(b"g\n", |s| got.push(s.to_owned()));
        assert_eq!(got, ["abc", "de", "fg"]);
    }

    #[test]
    fn mangohud_names() {
        assert_eq!(
            mangohud_game_name("vkcube_2026-12-07_21-32-58.csv"),
            Some("vkcube")
        );
        assert_eq!(
            mangohud_game_name("Cyber_Game_2026-12-07_21-32-58.csv"),
            Some("Cyber_Game")
        );
        assert_eq!(
            mangohud_game_name("vkcube_2026-12-07_21-32-58_summary.csv"),
            None
        );
        assert_eq!(mangohud_game_name("notes.txt"), None);
        // Nombres con caracteres de varios bytes: ni pánico ni falsos positivos.
        assert_eq!(
            mangohud_game_name("Ñandú_2026-12-07_21-32-58.csv"),
            Some("Ñandú")
        );
        assert_eq!(mangohud_game_name("ñabcdefghijklmnopqrs.csv"), None);
        assert_eq!(mangohud_game_name("ááááááááááááá.csv"), None);
    }

    /// Cabecera y filas reales de MangoHud 0.8.2 (capturadas en Fedora con vkcube).
    #[test]
    fn mangohud_real_log() {
        let real = include_bytes!("../testdata/mangohud-0.8.2.csv");
        let mut m = MangoCsv::default();
        // Se alimenta en trozos arbitrarios, como llega al leer un archivo que crece.
        for chunk in real.chunks(37) {
            m.feed(chunk);
        }
        let fps = m.take().expect("hay filas");
        assert!((55.0..65.0).contains(&fps), "fps {fps}");
        assert_eq!(m.take(), None, "ya se consumieron");
    }

    const PM_HEADER: &str = "Application,ProcessID,SwapChainAddress,Runtime,SyncInterval,PresentFlags,AllowsTearing,PresentMode,CPUStartTime,MsBetweenPresents,MsBetweenDisplayChange,MsInPresentAPI\n";

    #[test]
    fn presentmon_prefers_foreground_process() {
        let mut p = PresentMonCsv::default();
        let mut data = String::from(PM_HEADER);
        for _ in 0..10 {
            data.push_str(
                "game.exe,100,0x1,DXGI,0,0,1,Hardware: Independent Flip,1.0,8.333,8.3,0.1\n",
            );
        }
        for _ in 0..3 {
            data.push_str("browser.exe,200,0x2,DXGI,1,0,0,Composed: Flip,1.0,16.667,16.7,0.1\n");
        }
        p.feed(data.as_bytes());
        let (fps, name) = p.take(Some(200)).unwrap();
        assert_eq!(name, "browser.exe");
        assert!((fps - 60.0).abs() < 0.1);
    }

    #[test]
    fn presentmon_falls_back_to_busiest_game() {
        let mut p = PresentMonCsv::default();
        let mut data = String::from(PM_HEADER);
        for _ in 0..50 {
            data.push_str("dwm.exe,10,0x1,DXGI,0,0,0,Other,1.0,6.0,6.0,0.1\n");
        }
        for _ in 0..12 {
            data.push_str(
                "game.exe,100,0x1,DXGI,0,0,1,Hardware: Independent Flip,1.0,8.333,8.3,0.1\n",
            );
        }
        p.feed(data.as_bytes());
        // Atalaya (pid 999) en primer plano, sin cuadros: se elige el juego, no dwm.
        let (fps, name) = p.take(Some(999)).unwrap();
        assert_eq!(name, "game.exe");
        assert!((fps - 120.0).abs() < 0.2);
        assert_eq!(p.take(None), None);
    }
}

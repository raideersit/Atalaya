//! Temperaturas y ventiladores por hwmon (`/sys/class/hwmon`), sin lm_sensors ni procesos.
//!
//! Cada `temp*_input` y `fan*_input` se abre una vez y se relee con `pread`. Los chips de GPU se
//! dejan a la fuente de GPU, que comprueba antes si la tarjeta está en reposo.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use atalaya_core::{Cost, Fan, Snapshot, Source, SourceId, TempKind, TempSensor};

use super::parse;
use super::sources::ProcFile;

/// Una lectura que tarda más que esto (tiempo de reloj) se considera lenta. En el portátil de
/// pruebas: ventiladores por ACPI ~1 ms, `acpitz` ~0,5 ms, NVMe ~4,6 ms (comando SMART); los
/// sensores de CPU y GPU tardan 3–4 µs. Los lentos son el 95 % del coste de esta fuente.
const SLOW_READ: Duration = Duration::from_micros(250);
/// Cada cuánto se relee un sensor lento. Ventiladores y temperaturas de disco o placa cambian
/// despacio: 10 s basta para un monitor y recorta el coste de esta fuente unas cinco veces.
const SLOW_EVERY: Duration = Duration::from_secs(10);

pub(super) struct Thermal {
    root: PathBuf,
    temps: Vec<ProcFile>,
    fans: Vec<ProcFile>,
    /// Qué sensores son lentos (misma posición que `temps` y `fans`); se miden en `probe`.
    temp_slow: Vec<bool>,
    fan_slow: Vec<bool>,
    slow_threshold: Duration,
    last_slow: Option<Instant>,
    /// Posición en `snapshot.thermal.sensors` de la temperatura que se muestra como "CPU".
    cpu: Option<usize>,
}

impl Thermal {
    pub(super) fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            temps: Vec::new(),
            fans: Vec::new(),
            temp_slow: Vec::new(),
            fan_slow: Vec::new(),
            slow_threshold: SLOW_READ,
            last_slow: None,
            cpu: None,
        }
    }
}

/// Lee dos veces y devuelve lo que tardó la segunda (la primera calienta cachés) y su valor.
fn timed_read(f: &mut ProcFile) -> (Duration, Option<String>) {
    let _ = f.read();
    let t = Instant::now();
    let v = f.read().map(str::to_owned);
    (t.elapsed(), v)
}

pub(super) fn read_trim(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_owned())
}

/// Entradas de un directorio cuyo nombre es `prefixN_suffix`, ordenadas por N.
pub(super) fn indexed_entries(dir: &Path, prefix: &str, suffix: &str) -> Vec<u32> {
    let mut v: Vec<u32> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| parse::indexed(e.ok()?.file_name().to_str()?, prefix, suffix))
        .collect();
    v.sort_unstable();
    v
}

fn open(p: &Path) -> Option<ProcFile> {
    ProcFile::open(p.to_str()?, 32)
}

impl Source for Thermal {
    fn id(&self) -> SourceId {
        SourceId::Thermal
    }

    /// `nvme` lee el registro SMART en cada consulta: barato, pero no gratis.
    fn cost(&self) -> Cost {
        Cost::Medium
    }

    fn probe(&mut self, snap: &mut Snapshot) -> bool {
        let base = self.root.join("class/hwmon");
        let mut sensors = Vec::new();
        let mut fans = Vec::new();
        let mut best_cpu: Option<(u8, usize)> = None;

        for n in indexed_entries(&base, "hwmon", "") {
            let chip = base.join(format!("hwmon{n}"));
            let Some(name) = read_trim(&chip.join("name")) else {
                continue;
            };
            let Some(kind) = parse::classify_chip(&name) else {
                continue;
            };
            for t in indexed_entries(&chip, "temp", "_input") {
                let Some(mut f) = open(&chip.join(format!("temp{t}_input"))) else {
                    continue;
                };
                // Un sensor ilegible o con valores imposibles al arrancar no se vuelve a consultar.
                let (took, v) = timed_read(&mut f);
                if v.as_deref().and_then(parse::parse_millideg).is_none() {
                    continue;
                }
                self.temp_slow.push(took >= self.slow_threshold);
                let label = read_trim(&chip.join(format!("temp{t}_label")))
                    .unwrap_or_else(|| format!("temp{t}"));
                if kind == TempKind::Cpu {
                    let cand = (parse::cpu_label_rank(&label), sensors.len());
                    if best_cpu.map_or(true, |b| cand.0 < b.0) {
                        best_cpu = Some(cand);
                    }
                }
                sensors.push(TempSensor {
                    label: format!("{name} {label}"),
                    kind,
                    temp_c: None,
                });
                self.temps.push(f);
            }
            for i in indexed_entries(&chip, "fan", "_input") {
                let Some(mut f) = open(&chip.join(format!("fan{i}_input"))) else {
                    continue;
                };
                let (took, v) = timed_read(&mut f);
                if v.as_deref().and_then(parse::parse_u64).is_none() {
                    continue;
                }
                self.fan_slow.push(took >= self.slow_threshold);
                let label = read_trim(&chip.join(format!("fan{i}_label")))
                    .unwrap_or_else(|| format!("fan{i}"));
                fans.push(Fan {
                    label: format!("{name} {label}"),
                    rpm: None,
                });
                self.fans.push(f);
            }
        }
        self.cpu = best_cpu.map(|(_, i)| i);
        snap.thermal.sensors = sensors;
        snap.thermal.fans = fans;
        !self.temps.is_empty() || !self.fans.is_empty()
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        // Los sensores lentos se leen cada `SLOW_EVERY`; entre medias se conserva su último valor
        // (el `Snapshot` persiste entre muestras).
        let slow_due = self
            .last_slow
            .map_or(true, |t| now.saturating_duration_since(t) >= SLOW_EVERY);
        if slow_due {
            self.last_slow = Some(now);
        }
        let temps = self.temps.iter_mut().zip(&self.temp_slow);
        for ((f, &slow), s) in temps.zip(&mut out.thermal.sensors) {
            if !slow || slow_due {
                s.temp_c = f.read().and_then(parse::parse_millideg);
            }
        }
        let fans = self.fans.iter_mut().zip(&self.fan_slow);
        for ((f, &slow), fan) in fans.zip(&mut out.thermal.fans) {
            if !slow || slow_due {
                fan.rpm = f
                    .read()
                    .and_then(parse::parse_u64)
                    .and_then(|r| u32::try_from(r).ok());
            }
        }
        out.cpu.temp_c = self.cpu.and_then(|i| out.thermal.sensors[i].temp_c);
    }

    /// Tras una pausa los valores lentos guardados ya no son actuales: se relee todo.
    fn idle(&mut self) {
        self.last_slow = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::testfs::FakeFs;

    fn fake() -> FakeFs {
        let fs = FakeFs::new("hwmon");
        fs.file("class/hwmon/hwmon0/name", "acpitz");
        fs.file("class/hwmon/hwmon0/temp1_input", "33000");
        fs.file("class/hwmon/hwmon2/name", "k10temp");
        fs.file("class/hwmon/hwmon2/temp1_input", "61000");
        fs.file("class/hwmon/hwmon2/temp1_label", "Tctl");
        fs.file("class/hwmon/hwmon2/temp2_input", "51000");
        fs.file("class/hwmon/hwmon2/temp2_label", "Tdie");
        fs.file("class/hwmon/hwmon3/name", "amdgpu");
        fs.file("class/hwmon/hwmon3/temp1_input", "45000");
        fs.file("class/hwmon/hwmon10/name", "nvme");
        fs.file("class/hwmon/hwmon10/temp1_input", "-273150");
        fs.file("class/hwmon/hwmon10/temp2_input", "35850");
        fs.file("class/hwmon/hwmon10/temp2_label", "Sensor 1");
        fs.file("class/hwmon/hwmon11/name", "hp");
        fs.file("class/hwmon/hwmon11/fan1_input", "0");
        fs.file("class/hwmon/hwmon11/fan2_input", "2400");
        fs
    }

    #[test]
    fn reads_temps_fans_and_picks_tdie() {
        let fs = fake();
        let mut t = Thermal::new(fs.root());
        let mut s = Snapshot::default();
        assert!(t.probe(&mut s));
        let labels: Vec<&str> = s.thermal.sensors.iter().map(|x| x.label.as_str()).collect();
        // amdgpu queda fuera (lo lee la fuente de GPU); el sensor nvme imposible también.
        // hwmon10 va después de hwmon2: orden numérico, no alfabético.
        assert_eq!(
            labels,
            [
                "acpitz temp1",
                "k10temp Tctl",
                "k10temp Tdie",
                "nvme Sensor 1"
            ]
        );
        assert_eq!(s.thermal.sensors[3].kind, TempKind::Disk);
        assert_eq!(s.thermal.fans.len(), 2);

        t.sample(Instant::now(), &mut s);
        assert_eq!(s.cpu.temp_c, Some(51.0), "Tdie tiene prioridad sobre Tctl");
        assert_eq!(s.thermal.sensors[3].temp_c, Some(35.85));
        assert_eq!(s.thermal.fans[0].rpm, Some(0), "0 RPM es un dato válido");
        assert_eq!(s.thermal.fans[1].rpm, Some(2400));

        fs.file("class/hwmon/hwmon2/temp2_input", "55000");
        t.sample(Instant::now(), &mut s);
        assert_eq!(s.cpu.temp_c, Some(55.0), "relee el mismo descriptor");
    }

    #[test]
    fn no_hwmon_means_absent() {
        let fs = FakeFs::new("hwmon-empty");
        let mut t = Thermal::new(fs.root());
        assert!(!t.probe(&mut Snapshot::default()));
    }

    #[test]
    fn slow_sensors_are_read_less_often() {
        let fs = fake();
        let mut t = Thermal::new(fs.root());
        // Umbral cero: todo cuenta como lento (las lecturas de un sysfs falso son instantáneas).
        t.slow_threshold = Duration::ZERO;
        let mut s = Snapshot::default();
        assert!(t.probe(&mut s));
        let t0 = Instant::now();
        t.sample(t0, &mut s);
        assert_eq!(s.thermal.sensors[3].temp_c, Some(35.85));

        // El archivo cambia, pero dentro de los 10 s no se vuelve a leer.
        fs.file("class/hwmon/hwmon10/temp2_input", "40000");
        fs.file("class/hwmon/hwmon11/fan2_input", "3000");
        t.sample(t0 + Duration::from_secs(2), &mut s);
        assert_eq!(s.thermal.sensors[3].temp_c, Some(35.85), "valor conservado");
        assert_eq!(s.thermal.fans[1].rpm, Some(2400));

        // Pasado el plazo se relee.
        t.sample(t0 + SLOW_EVERY, &mut s);
        assert_eq!(s.thermal.sensors[3].temp_c, Some(40.0));
        assert_eq!(s.thermal.fans[1].rpm, Some(3000));

        // Tras una pausa (`idle`) se relee en la siguiente muestra aunque no haya pasado el plazo.
        fs.file("class/hwmon/hwmon10/temp2_input", "41000");
        t.idle();
        t.sample(t0 + SLOW_EVERY + Duration::from_secs(1), &mut s);
        assert_eq!(s.thermal.sensors[3].temp_c, Some(41.0));
    }

    #[test]
    fn fast_sensors_are_read_every_time() {
        let fs = fake();
        let mut t = Thermal::new(fs.root());
        // Umbral enorme: nada es lento.
        t.slow_threshold = Duration::from_secs(3600);
        let mut s = Snapshot::default();
        assert!(t.probe(&mut s));
        let t0 = Instant::now();
        t.sample(t0, &mut s);
        fs.file("class/hwmon/hwmon2/temp2_input", "60000");
        t.sample(t0 + Duration::from_secs(2), &mut s);
        assert_eq!(
            s.cpu.temp_c,
            Some(60.0),
            "la temperatura de CPU sigue siendo de 2 s"
        );
    }
}

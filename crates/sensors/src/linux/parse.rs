//! Parseo de `/proc` y sysfs. Funciones puras, sin E/S: se prueban en cualquier sistema con
//! muestras reales y no asignan memoria.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use atalaya_core::CpuTimes;

/// Recorre las líneas `cpu` y `cpuN` de `/proc/stat`. `f(None, t)` es el total; `f(Some(n), t)`,
/// el núcleo lógico `n`. Ignora una última línea cortada si el búfer no alcanzó a leer todo.
pub fn parse_stat(buf: &str, mut f: impl FnMut(Option<usize>, CpuTimes)) {
    let complete = &buf[..buf.rfind('\n').map_or(0, |i| i + 1)];
    for line in complete.lines() {
        let mut it = line.split_ascii_whitespace();
        let Some(tag) = it.next().and_then(|t| t.strip_prefix("cpu")) else {
            break; // las líneas cpu van primero; el resto no interesa
        };
        let id = if tag.is_empty() {
            None
        } else if let Ok(n) = tag.parse::<usize>() {
            Some(n)
        } else {
            continue;
        };
        // user nice system idle iowait irq softirq steal (guest ya está dentro de user/nice)
        let mut v = [0u64; 8];
        let mut count = 0;
        for (slot, tok) in v.iter_mut().zip(it) {
            let Ok(x) = tok.parse() else { break };
            *slot = x;
            count += 1;
        }
        if count < 4 {
            continue;
        }
        let total: u64 = v.iter().sum();
        let idle = v[3] + v[4];
        f(
            id,
            CpuTimes {
                busy: total.saturating_sub(idle),
                total,
            },
        );
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MemInfo {
    pub total: Option<u64>,
    pub available: Option<u64>,
    pub swap_total: Option<u64>,
    pub swap_free: Option<u64>,
}

/// `/proc/meminfo`, en bytes.
pub fn parse_meminfo(buf: &str) -> MemInfo {
    let mut m = MemInfo::default();
    for line in buf.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let slot = match key {
            "MemTotal" => &mut m.total,
            "MemAvailable" => &mut m.available,
            "SwapTotal" => &mut m.swap_total,
            "SwapFree" => &mut m.swap_free,
            _ => continue,
        };
        let mut it = rest.split_ascii_whitespace();
        let Some(n) = it.next().and_then(|n| n.parse::<u64>().ok()) else {
            continue;
        };
        let mult = match it.next() {
            Some("kB") => 1024,
            None => 1,
            _ => continue,
        };
        *slot = Some(n * mult);
    }
    m
}

/// Suma bytes leídos y escritos de los dispositivos de `names` en `/proc/diskstats`.
/// Devuelve `(leídos, escritos, dispositivos encontrados)`. Los sectores son siempre de 512 B.
pub fn parse_diskstats<S: AsRef<str>>(buf: &str, names: &[S]) -> (u64, u64, usize) {
    let (mut read, mut written, mut found) = (0u64, 0u64, 0usize);
    for line in buf.lines() {
        let mut it = line.split_ascii_whitespace();
        let Some(name) = it.nth(2) else { continue };
        if !names.iter().any(|n| n.as_ref() == name) {
            continue;
        }
        // tras el nombre: reads, merges, sectores leídos, ms, writes, merges, sectores escritos
        let f: [Option<u64>; 7] = std::array::from_fn(|_| it.next().and_then(|x| x.parse().ok()));
        if let (Some(rs), Some(ws)) = (f[2], f[6]) {
            read += rs * 512;
            written += ws * 512;
            found += 1;
        }
    }
    (read, written, found)
}

/// `/proc/net/dev`: suma `(bytes recibidos, bytes enviados)` de las interfaces para las que
/// `wanted(nombre)` devuelve `true`.
pub fn parse_net_dev(buf: &str, mut wanted: impl FnMut(&str) -> bool) -> (u64, u64) {
    let (mut rx, mut tx) = (0u64, 0u64);
    for line in buf.lines() {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if !wanted(name) {
            continue;
        }
        let mut it = rest.split_ascii_whitespace();
        let r = it.next().and_then(|x| x.parse::<u64>().ok());
        let t = it.nth(7).and_then(|x| x.parse::<u64>().ok());
        if let (Some(r), Some(t)) = (r, t) {
            rx += r;
            tx += t;
        }
    }
    (rx, tx)
}

/// Dispositivos de bloque que cuentan como "disco físico": se descartan los virtuales que solo
/// repiten el tráfico de otro (dm-*, md*, loop*, zram*, ram*, sr*, nbd*).
pub fn is_physical_disk(name: &str) -> bool {
    const VIRTUAL: [&str; 7] = ["dm-", "md", "loop", "zram", "ram", "sr", "nbd"];
    !VIRTUAL.iter().any(|p| name.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "\
cpu  1000 100 400 8000 500 20 30 0 0 0
cpu0 250 25 100 2000 125 5 8 0 0 0
cpu1 250 25 100 2000 125 5 7 0 0 0
cpu3 500 50 200 4000 250 10 15 0 0 0
intr 1234 5 6 7
ctxt 99
";

    #[test]
    fn stat_total_and_cores() {
        let mut total = None;
        let mut cores = Vec::new();
        parse_stat(STAT, |id, t| match id {
            None => total = Some(t),
            Some(n) => cores.push((n, t)),
        });
        // total = 1000+100+400+8000+500+20+30 = 10050; idle = 8000+500
        assert_eq!(
            total,
            Some(CpuTimes {
                busy: 1550,
                total: 10050
            })
        );
        // núcleos con huecos de numeración (cpu2 desconectado)
        assert_eq!(cores.iter().map(|c| c.0).collect::<Vec<_>>(), vec![0, 1, 3]);
        assert_eq!(cores[0].1.total, 2513);
    }

    #[test]
    fn stat_ignores_truncated_last_line() {
        let cut = "cpu  1 1 1 10 0 0 0 0\ncpu0 1 1 1 10 0 0 0 0\ncpu1 5 5";
        let mut n = 0;
        parse_stat(cut, |_, _| n += 1);
        assert_eq!(n, 2);
    }

    #[test]
    fn stat_garbage_does_not_panic() {
        parse_stat("", |_, _| panic!());
        parse_stat("cpu\n", |_, _| panic!());
        parse_stat("cpufoo 1 2 3 4\n", |_, _| panic!());
        parse_stat("cpu  a b c d\n", |_, _| panic!());
    }

    #[test]
    fn meminfo_in_bytes() {
        let m = parse_meminfo(
            "MemTotal:        8000 kB\nMemFree: 100 kB\nMemAvailable:    3000 kB\nSwapTotal:  2000 kB\nSwapFree:  500 kB\n",
        );
        assert_eq!(
            m,
            MemInfo {
                total: Some(8000 * 1024),
                available: Some(3000 * 1024),
                swap_total: Some(2000 * 1024),
                swap_free: Some(500 * 1024),
            }
        );
    }

    #[test]
    fn meminfo_missing_fields_are_none() {
        let m = parse_meminfo("MemTotal: 10 kB\n");
        assert_eq!(m.total, Some(10 * 1024));
        assert_eq!(m.available, None);
        assert_eq!(m.swap_total, None);
    }

    const DISKSTATS: &str = "\
 259       0 nvme0n1 1000 0 2000 50 500 0 4000 30 0 80 80 0 0 0 0 0 0
 259       1 nvme0n1p1 900 0 1800 40 400 0 3000 20 0 70 70 0 0 0 0 0 0
 253       0 dm-0 1000 0 2000 50 500 0 4000 30 0 80 80 0 0 0 0 0 0
   8       0 sda 10 0 20 5 30 0 40 3 0 8 8 0 0 0 0 0 0
";

    #[test]
    fn diskstats_sums_only_requested_devices() {
        let (r, w, n) = parse_diskstats(DISKSTATS, &["nvme0n1", "sda"]);
        assert_eq!((r, w, n), ((2000 + 20) * 512, (4000 + 40) * 512, 2));
        assert_eq!(parse_diskstats(DISKSTATS, &["nope"]), (0, 0, 0));
    }

    #[test]
    fn physical_disk_filter() {
        for n in ["nvme0n1", "sda", "vda", "mmcblk0", "xvda"] {
            assert!(is_physical_disk(n), "{n}");
        }
        for n in ["dm-0", "md127", "loop3", "zram0", "ram0", "sr0", "nbd1"] {
            assert!(!is_physical_disk(n), "{n}");
        }
    }

    const NETDEV: &str = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 5000 10 0 0 0 0 0 0 5000 10 0 0 0 0 0 0
wlp2s0: 1000 20 0 0 0 0 0 0 300 15 0 0 0 0 0 0
 eth0:2000 30 0 0 0 0 0 0 700 25 0 0 0 0 0 0
";

    #[test]
    fn net_dev_sums_wanted_interfaces() {
        assert_eq!(parse_net_dev(NETDEV, |n| n != "lo"), (3000, 1000));
        assert_eq!(parse_net_dev(NETDEV, |n| n == "lo"), (5000, 5000));
        assert_eq!(parse_net_dev(NETDEV, |_| false), (0, 0));
    }

    #[test]
    fn net_dev_handles_name_glued_to_counter() {
        // Con contadores de 10+ dígitos el kernel no deja espacio tras los dos puntos.
        let s = "  eth0:1234567890 1 0 0 0 0 0 0 987654321 1 0 0 0 0 0 0\n";
        assert_eq!(parse_net_dev(s, |_| true), (1234567890, 987654321));
    }
}

// ---------------------------------------------------------------------------------------------
// hwmon y GPU (Fase 3)
// ---------------------------------------------------------------------------------------------

use atalaya_core::TempKind;

/// Valor de `temp*_input` (miligrados) en °C. Descarta lecturas imposibles, que algunos chips
/// devuelven cuando la sonda no está conectada (-273, 127, 255…): mejor N/D que un dato falso.
pub fn parse_millideg(s: &str) -> Option<f32> {
    let c = s.trim().parse::<i64>().ok()? as f32 / 1000.0;
    (-40.0..=150.0).contains(&c).then_some(c)
}

/// Entero sin signo de un archivo de sysfs (`fan1_input`, `gpu_busy_percent`, `mem_info_*`).
pub fn parse_u64(s: &str) -> Option<u64> {
    s.trim().parse().ok()
}

/// Qué tipo de temperatura da un chip hwmon. `None` = pertenece a una GPU (la lee la fuente de
/// GPU, que sabe no despertarla) o no tiene temperaturas útiles.
pub fn classify_chip(name: &str) -> Option<TempKind> {
    match name {
        "amdgpu" | "radeon" | "nouveau" | "i915" | "xe" | "nvidia" => None,
        "k10temp" | "coretemp" | "zenpower" | "cpu_thermal" | "via_cputemp" => Some(TempKind::Cpu),
        "nvme" | "drivetemp" => Some(TempKind::Disk),
        n if n.starts_with("nct")
            || n.starts_with("it8")
            || n.starts_with("w83")
            || n.starts_with("f718")
            || n.starts_with("asus")
            || n.starts_with("gigabyte") =>
        {
            Some(TempKind::Board)
        }
        _ => Some(TempKind::Other),
    }
}

/// Prioridad de una etiqueta para elegir LA temperatura de CPU (menor es mejor). En Ryzen,
/// `Tctl` puede llevar un desplazamiento sumado; `Tdie` es la real cuando existe.
pub fn cpu_label_rank(label: &str) -> u8 {
    match label {
        "Tdie" => 0,
        "Package id 0" => 0,
        "Tctl" => 1,
        _ => 2,
    }
}

/// Número `N` de un nombre `prefixN_suffix` (p. ej. `temp3_input` → 3).
pub fn indexed(name: &str, prefix: &str, suffix: &str) -> Option<u32> {
    name.strip_prefix(prefix)?
        .strip_suffix(suffix)?
        .parse()
        .ok()
}

/// Busca el nombre de un dispositivo en el texto de `pci.ids`. `vendor` y `device` en
/// hexadecimal de 4 dígitos, minúsculas. Devuelve (fabricante, dispositivo).
pub fn pci_ids_lookup<'a>(
    lines: impl Iterator<Item = &'a str>,
    vendor: &str,
    device: &str,
) -> Option<String> {
    let mut in_vendor = false;
    for line in lines {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if !line.starts_with('\t') {
            if in_vendor {
                return None; // se acabó el bloque del fabricante sin encontrarlo
            }
            in_vendor = line.starts_with(vendor) && line[vendor.len()..].starts_with("  ");
            continue;
        }
        if in_vendor && !line.starts_with("\t\t") {
            if let Some(rest) = line[1..].strip_prefix(device) {
                if let Some(name) = rest.strip_prefix("  ") {
                    return Some(name.trim().to_owned());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod sensor_tests {
    use super::*;

    #[test]
    fn millidegrees() {
        assert_eq!(parse_millideg("33375\n"), Some(33.375));
        assert_eq!(parse_millideg("-273150"), None);
        assert_eq!(parse_millideg("255000"), None);
        assert_eq!(parse_millideg("garbage"), None);
    }

    #[test]
    fn chip_classification() {
        assert_eq!(classify_chip("k10temp"), Some(TempKind::Cpu));
        assert_eq!(classify_chip("coretemp"), Some(TempKind::Cpu));
        assert_eq!(classify_chip("nvme"), Some(TempKind::Disk));
        assert_eq!(classify_chip("nct6798"), Some(TempKind::Board));
        assert_eq!(classify_chip("acpitz"), Some(TempKind::Other));
        assert_eq!(classify_chip("amdgpu"), None);
        assert_eq!(classify_chip("nouveau"), None);
    }

    #[test]
    fn tdie_beats_tctl() {
        assert!(cpu_label_rank("Tdie") < cpu_label_rank("Tctl"));
        assert!(cpu_label_rank("Tctl") < cpu_label_rank("Tccd1"));
    }

    #[test]
    fn indexed_names() {
        assert_eq!(indexed("temp3_input", "temp", "_input"), Some(3));
        assert_eq!(indexed("temp3_label", "temp", "_input"), None);
        assert_eq!(indexed("fan12_input", "fan", "_input"), Some(12));
    }

    #[test]
    fn pci_ids() {
        let db = "# comment\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t1636  Renoir [Radeon Vega Series / Radeon Vega Mobile Series]\n\t\t1002 1636  Subsystem\n\t16360  Fake\n10de  NVIDIA Corporation\n\t1c8d  GP107M [GeForce GTX 1050 Mobile]\n";
        assert_eq!(
            pci_ids_lookup(db.lines(), "1002", "1636").as_deref(),
            Some("Renoir [Radeon Vega Series / Radeon Vega Mobile Series]")
        );
        assert_eq!(
            pci_ids_lookup(db.lines(), "10de", "1c8d").as_deref(),
            Some("GP107M [GeForce GTX 1050 Mobile]")
        );
        assert_eq!(pci_ids_lookup(db.lines(), "1002", "9999"), None);
        assert_eq!(pci_ids_lookup(db.lines(), "8086", "3e9b"), None);
    }
}

// ---------------------------------------------------------------------------------------------
// Autodiagnóstico (Fase 5)
// ---------------------------------------------------------------------------------------------

/// `utime + stime` en ticks de `/proc/PID/stat`. El nombre del proceso puede llevar espacios y
/// paréntesis: se corta tras el último ')'.
pub fn parse_self_ticks(buf: &str) -> Option<u64> {
    let rest = &buf[buf.rfind(')')? + 1..];
    let mut f = rest.split_ascii_whitespace().skip(11);
    let utime: u64 = f.next()?.parse().ok()?;
    let stime: u64 = f.next()?.parse().ok()?;
    Some(utime + stime)
}

/// Valor en bytes de una línea `Clave:   1234 kB` de `smaps_rollup`.
pub fn parse_kb_bytes(buf: &str, key: &str) -> Option<u64> {
    let line = buf.lines().find(|l| l.starts_with(key))?;
    let kb: u64 = line[key.len()..]
        .split_ascii_whitespace()
        .next()?
        .parse()
        .ok()?;
    Some(kb * 1024)
}

#[cfg(test)]
mod self_tests {
    use super::*;

    #[test]
    fn self_ticks_with_hostile_name() {
        let line = "42 (a) b (c) S 1 42 42 0 -1 4194560 100 0 0 0 150 50 0 0 20 0 1 0 100 1000 100";
        assert_eq!(parse_self_ticks(line), Some(200));
        assert_eq!(parse_self_ticks("garbage"), None);
    }

    #[test]
    fn pss_in_bytes() {
        let c = "Rss:  2000 kB\nPss:  1500 kB\nPss_Anon:  10 kB\n";
        assert_eq!(parse_kb_bytes(c, "Pss:"), Some(1500 * 1024));
        assert_eq!(parse_kb_bytes(c, "Nope:"), None);
    }
}

use std::collections::HashMap;
use std::fs;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Ticks de reloj por segundo; en Linux es 100 en todas las arquitecturas usuales.
const CLK_TCK: f64 = 100.0;

#[derive(Debug, PartialEq)]
pub struct Args {
    pub pid: u32,
    pub duration: Duration,
    pub interval: Duration,
    pub max_cpu: f64,
    pub max_ram_mb: f64,
}

pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut pid = None;
    let mut duration = 300.0;
    let mut interval = 1.0;
    let mut max_cpu = 2.0;
    let mut max_ram_mb = 80.0;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = |name: &str| -> Result<f64, String> {
            it.next()
                .ok_or_else(|| format!("falta el valor de {name}"))?
                .parse::<f64>()
                .map_err(|_| format!("valor inválido para {name}"))
        };
        match flag.as_str() {
            "--pid" => pid = Some(value("--pid")? as u32),
            "--duration" => duration = value("--duration")?,
            "--interval" => interval = value("--interval")?,
            "--max-cpu" => max_cpu = value("--max-cpu")?,
            "--max-ram-mb" => max_ram_mb = value("--max-ram-mb")?,
            other => return Err(format!("argumento desconocido: {other}")),
        }
    }
    if duration <= 0.0 || interval <= 0.0 {
        return Err("--duration e --interval deben ser positivos".into());
    }
    Ok(Args {
        pid: pid.ok_or("falta --pid")?,
        duration: Duration::from_secs_f64(duration),
        interval: Duration::from_secs_f64(interval),
        max_cpu,
        max_ram_mb,
    })
}

/// Devuelve (ppid, utime + stime en ticks) a partir del contenido de `/proc/PID/stat`.
/// El nombre del proceso puede contener espacios y paréntesis: se corta tras el último ')'.
pub fn parse_stat(content: &str) -> Option<(u32, u64)> {
    let rest = &content[content.rfind(')')? + 1..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    // f[0]=estado, f[1]=ppid, f[11]=utime, f[12]=stime
    let ppid = f.get(1)?.parse().ok()?;
    let utime: u64 = f.get(11)?.parse().ok()?;
    let stime: u64 = f.get(12)?.parse().ok()?;
    Some((ppid, utime + stime))
}

/// Extrae un valor en kB de líneas tipo "Pss:   1234 kB".
pub fn parse_kb(content: &str, key: &str) -> Option<u64> {
    content
        .lines()
        .find(|l| l.starts_with(key))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

fn parse_write_bytes(content: &str) -> Option<u64> {
    content
        .lines()
        .find_map(|l| l.strip_prefix("write_bytes:"))?
        .trim()
        .parse()
        .ok()
}

#[derive(Default, Clone, Copy)]
struct Reading {
    cpu_ticks: u64,
    pss_kb: u64,
    write_bytes: u64,
    procs: usize,
}

/// Lee el árbol de procesos que cuelga de `root` (incluido).
fn read_tree(root: u32) -> Option<Reading> {
    let mut parent_of: HashMap<u32, (u32, u64)> = HashMap::new();
    for entry in fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        if let Some((ppid, ticks)) = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|c| parse_stat(&c))
        {
            parent_of.insert(pid, (ppid, ticks));
        }
    }
    if !parent_of.contains_key(&root) {
        return None;
    }
    let mut r = Reading::default();
    for (&pid, &(_, ticks)) in &parent_of {
        let mut cur = pid;
        let mut in_tree = false;
        for _ in 0..64 {
            if cur == root {
                in_tree = true;
                break;
            }
            match parent_of.get(&cur) {
                Some(&(pp, _)) if pp != 0 => cur = pp,
                _ => break,
            }
        }
        if !in_tree {
            continue;
        }
        r.procs += 1;
        r.cpu_ticks += ticks;
        if let Ok(c) = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
            r.pss_kb += parse_kb(&c, "Pss:").unwrap_or(0);
        }
        if let Ok(c) = fs::read_to_string(format!("/proc/{pid}/io")) {
            r.write_bytes += parse_write_bytes(&c).unwrap_or(0);
        }
    }
    Some(r)
}

pub fn run() -> i32 {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            eprintln!(
                "uso: perfdash-bench --pid N [--duration s=300] [--interval s=1] [--max-cpu %=2] [--max-ram-mb MB=80]"
            );
            return 2;
        }
    };

    let Some(first) = read_tree(args.pid) else {
        eprintln!("error: el proceso {} no existe", args.pid);
        return 2;
    };
    let start = Instant::now();
    let mut last = first;
    let mut ram_max_kb = first.pss_kb;
    let mut ram_sum_kb = 0u128;
    let mut samples = 0u64;

    while start.elapsed() < args.duration {
        sleep(args.interval);
        let Some(cur) = read_tree(args.pid) else {
            eprintln!("aviso: el proceso terminó antes de completar la ventana");
            break;
        };
        ram_max_kb = ram_max_kb.max(cur.pss_kb);
        ram_sum_kb += cur.pss_kb as u128;
        samples += 1;
        last = cur;
    }

    let elapsed = start.elapsed().as_secs_f64();
    let cpu = (last.cpu_ticks.saturating_sub(first.cpu_ticks)) as f64 / CLK_TCK / elapsed * 100.0;
    let ncores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let ram_avg_mb = if samples > 0 {
        ram_sum_kb as f64 / samples as f64 / 1024.0
    } else {
        0.0
    };
    let ram_max_mb = ram_max_kb as f64 / 1024.0;
    let written = last.write_bytes.saturating_sub(first.write_bytes);

    println!(
        "Ventana: {elapsed:.0} s, {samples} muestras, {} proceso(s) en el árbol",
        last.procs
    );
    println!(
        "CPU:   {cpu:.2} % de un núcleo  ({:.2} % estilo Administrador de tareas, {ncores:.0} núcleos)",
        cpu / ncores
    );
    println!("RAM:   {ram_avg_mb:.1} MB PSS promedio, {ram_max_mb:.1} MB máximo");
    println!("Disco: {written} bytes escritos");

    let mut ok = true;
    if cpu >= args.max_cpu {
        println!("FALLA: CPU {cpu:.2} % >= {:.2} %", args.max_cpu);
        ok = false;
    }
    if ram_max_mb >= args.max_ram_mb {
        println!("FALLA: RAM {ram_max_mb:.1} MB >= {:.1} MB", args.max_ram_mb);
        ok = false;
    }
    if written > 0 {
        println!("FALLA: hubo {written} bytes de escritura a disco (el presupuesto es 0)");
        ok = false;
    }
    if ok {
        println!("OK: dentro del presupuesto");
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stat_with_spaces_in_name() {
        let line = "1234 (my (weird) app) S 1 1234 1234 0 -1 4194560 100 0 0 0 150 50 0 0 20 0 1 0 100 1000 100";
        assert_eq!(parse_stat(line), Some((1, 200)));
    }

    #[test]
    fn parses_kb_lines() {
        let c = "Rss:  2000 kB\nPss:  1500 kB\nPss_Anon: 10 kB\n";
        assert_eq!(parse_kb(c, "Pss:"), Some(1500));
        assert_eq!(parse_kb(c, "Missing:"), None);
    }

    #[test]
    fn parses_write_bytes() {
        assert_eq!(
            parse_write_bytes("rchar: 1\nwrite_bytes: 4096\n"),
            Some(4096)
        );
    }

    #[test]
    fn parses_args_and_defaults() {
        let a = parse_args(&["--pid".into(), "42".into()]).unwrap();
        assert_eq!(a.pid, 42);
        assert_eq!(a.max_ram_mb, 80.0);
        assert!(parse_args(&[]).is_err());
        assert!(parse_args(&["--pid".into(), "1".into(), "--x".into()]).is_err());
    }

    #[test]
    fn reads_own_process() {
        let r = read_tree(std::process::id()).expect("debe poder leerse a sí mismo");
        assert!(r.procs >= 1);
    }
}

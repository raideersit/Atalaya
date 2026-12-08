//! Mide cuánto cuesta cada fuente de métricas: tiempo de CPU y de reloj por muestra, y lo que
//! eso significa como % de un núcleo con el intervalo por defecto del panel visible.
//!
//! `cargo run --release -p atalaya-sensors --example cost -- [muestras=300] [fuente]`
//!
//! La CPU se mide con el reloj de CPU del hilo (Linux: `CLOCK_THREAD_CPUTIME_ID`; Windows:
//! `GetThreadTimes`, de resolución gruesa, por eso se promedia sobre muchas muestras). Una lectura
//! que bloquea esperando al hardware (un SSD, el controlador de un portátil) cuesta tiempo de
//! reloj pero casi nada de CPU: se ven las dos cifras.

use std::time::{Duration, Instant};

use atalaya_core::{Config, Mode, Snapshot};

#[cfg(target_os = "linux")]
fn thread_cpu() -> Duration {
    // SAFETY: clock_gettime con un timespec válido.
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
}

#[cfg(windows)]
fn thread_cpu() -> Duration {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let z = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut c, mut e, mut k, mut u) = (z, z, z, z);
    // SAFETY: pseudo-handle del hilo actual; estructuras POD.
    unsafe { GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u) };
    let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    Duration::from_nanos((ft(k) + ft(u)) * 100)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn thread_cpu() -> Duration {
    Duration::ZERO
}

fn main() {
    let mut args = std::env::args().skip(1);
    let n: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(300);
    let only = args.next();

    let config = Config::default();
    let mut snap = Snapshot::default();
    let mut rows = Vec::new();
    for mut s in atalaya_sensors::default_sources(&config) {
        let name = s.id().name();
        if only.as_deref().is_some_and(|o| o != name) {
            continue;
        }
        if !s.probe(&mut snap) {
            println!("{name:<12} no existe en este equipo");
            continue;
        }
        for _ in 0..5 {
            s.sample(Instant::now(), &mut snap);
            std::thread::sleep(Duration::from_millis(2));
        }
        let (mut cpu, mut wall) = (Duration::ZERO, Duration::ZERO);
        let mut worst = Duration::ZERO;
        for _ in 0..n {
            std::thread::sleep(Duration::from_millis(2));
            let (c0, t0) = (thread_cpu(), Instant::now());
            s.sample(t0, &mut snap);
            let (c1, t1) = (thread_cpu(), Instant::now());
            cpu += c1.saturating_sub(c0);
            wall += t1 - t0;
            worst = worst.max(t1 - t0);
        }
        let per = |d: Duration| d.as_secs_f64() * 1e6 / n as f64;
        let interval = config
            .get(s.id())
            .interval(Mode::Visible)
            .map(|d| d.as_secs_f64());
        // Coste sostenido en % de un núcleo a ese intervalo.
        let pct = interval.map(|i| per(cpu) / 1e6 / i * 100.0);
        rows.push((name, per(cpu), per(wall), worst, interval, pct));
    }
    rows.sort_by(|a, b| b.5.partial_cmp(&a.5).unwrap_or(std::cmp::Ordering::Equal));
    println!(
        "{:<12}{:>12}{:>12}{:>12}{:>10}{:>14}",
        "fuente", "CPU µs", "reloj µs", "peor µs", "cada", "% de 1 núcleo"
    );
    for (name, cpu, wall, worst, interval, pct) in rows {
        println!(
            "{name:<12}{cpu:>12.1}{wall:>12.1}{:>12.0}{:>10}{:>14}",
            worst.as_secs_f64() * 1e6,
            interval.map_or("apagada".into(), |i| format!("{i:.0} s")),
            pct.map_or("—".into(), |p| format!("{p:.3} %")),
        );
    }
}

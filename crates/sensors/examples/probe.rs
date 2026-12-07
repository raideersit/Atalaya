//! Imprime lo que miden las fuentes del sistema actual durante unos segundos.
//! `cargo run -p atalaya-sensors --example probe -- [segundos]`

use std::time::{Duration, Instant};

use atalaya_core::{Snapshot, SourceId};

fn main() {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(4);
    let mut snap = Snapshot::default();
    let mut sources = atalaya_sensors::default_sources();
    sources.retain_mut(|s| {
        let ok = s.probe(&mut snap);
        println!(
            "{:<10} {}",
            s.id().name(),
            if ok {
                "disponible"
            } else {
                "N/D (no existe en este equipo)"
            }
        );
        ok
    });
    let _ = SourceId::ALL;
    for _ in 0..=secs {
        let now = Instant::now();
        for s in &mut sources {
            s.sample(now, &mut snap);
        }
        let fmt = |v: Option<f32>| v.map_or("N/D".into(), |x| format!("{x:.1}%"));
        let mb =
            |v: Option<u64>| v.map_or("N/D".into(), |x| format!("{:.0} MB", x as f64 / 1048576.0));
        let rate = |v: Option<f64>| v.map_or("N/D".into(), |x| format!("{:.1} KB/s", x / 1024.0));
        println!(
            "CPU {} | RAM {} / {} (swap {} / {}) | disco R {} W {} | red ↓ {} ↑ {}",
            fmt(snap.cpu.usage),
            mb(snap.memory.used),
            mb(snap.memory.total),
            mb(snap.memory.swap_used),
            mb(snap.memory.swap_total),
            rate(snap.disk.read_bps),
            rate(snap.disk.write_bps),
            rate(snap.net.down_bps),
            rate(snap.net.up_bps),
        );
        if !snap.cpu.cores.is_empty() {
            let cores: Vec<String> = snap
                .cpu
                .cores
                .iter()
                .map(|c| {
                    format!(
                        "{}@{}",
                        fmt(c.usage),
                        c.freq_mhz.map_or("N/D".into(), |f| format!("{f}MHz"))
                    )
                })
                .collect();
            println!("  núcleos: {}", cores.join("  "));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

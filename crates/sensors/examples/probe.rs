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
        let temp = |v: Option<f32>| v.map_or("N/D".into(), |x| format!("{x:.1}°C"));
        println!("  CPU temp {}", temp(snap.cpu.temp_c));
        for g in &snap.gpus {
            println!(
                "  GPU {} [{:?}, {:?}] uso {} | VRAM {} / {} | compartida {} / {} | {} | {} | vent {} {}",
                g.name,
                g.vendor,
                g.power,
                fmt(g.usage),
                mb(g.vram_used),
                mb(g.vram_total),
                mb(g.shared_used),
                mb(g.shared_total),
                temp(g.temp_c),
                g.freq_mhz.map_or("N/D".into(), |f| format!("{f} MHz")),
                g.fan_rpm.map_or("N/D".into(), |r| format!("{r} RPM")),
                g.fan_pct.map_or(String::new(), |p| format!("{p:.0}%")),
            );
        }
        for t in &snap.thermal.sensors {
            println!("  {:<22} {:?} {}", t.label, t.kind, temp(t.temp_c));
        }
        for f in &snap.thermal.fans {
            println!(
                "  {:<22} {}",
                f.label,
                f.rpm.map_or("N/D".into(), |r| format!("{r} RPM"))
            );
        }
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

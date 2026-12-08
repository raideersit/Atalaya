//! Del estado del recolector a lo que muestra el panel: textos y gráficos de cada tarjeta.
//!
//! No depende de Slint, así que se prueba sin ventana. Un valor ausente se muestra como "N/D"
//! y se corta el gráfico; nunca se muestra un valor inventado.

use atalaya_core::{
    nice_max, series_max, write_path, GpuPower, Series, State, TempKind, Widget, HISTORY_LEN,
};

pub struct CardView {
    pub widget: Widget,
    pub title: &'static str,
    pub value: String,
    pub detail: String,
    /// Comandos del `Path` de la serie principal y de la secundaria (vacío = sin línea).
    pub graph: String,
    pub graph2: String,
    pub show_graph: bool,
}

const ND: &str = "N/D";

fn pct(v: Option<f32>) -> String {
    v.map_or(ND.into(), |x| format!("{x:.0} %"))
}

fn temp(v: Option<f32>) -> String {
    v.map_or(ND.into(), |x| format!("{x:.0} °C"))
}

fn ms(v: Option<f32>) -> String {
    v.map_or(ND.into(), |x| {
        if x < 10.0 {
            format!("{x:.1} ms")
        } else {
            format!("{x:.0} ms")
        }
    })
}

pub fn bytes(v: Option<u64>) -> String {
    v.map_or(ND.into(), |b| {
        let mb = b as f64 / 1_048_576.0;
        if mb >= 1024.0 {
            format!("{:.1} GB", mb / 1024.0)
        } else {
            format!("{mb:.0} MB")
        }
    })
}

pub fn rate(v: Option<f64>) -> String {
    v.map_or(ND.into(), |b| {
        if b >= 1_048_576.0 {
            format!("{:.1} MB/s", b / 1_048_576.0)
        } else {
            format!("{:.0} KB/s", b / 1024.0)
        }
    })
}

fn mhz(v: Option<f32>) -> String {
    v.map_or(ND.into(), |m| {
        if m >= 1000.0 {
            format!("{:.2} GHz", m / 1000.0)
        } else {
            format!("{m:.0} MHz")
        }
    })
}

fn path(s: &Series, max: f32) -> String {
    let mut out = String::with_capacity(HISTORY_LEN * 14);
    write_path(&mut out, s.len(), s.iter(), max);
    out
}

/// Dos series con el mismo techo, autoescalado a un valor redondo.
fn paths2(a: &Series, b: &Series, floor: f32) -> (String, String) {
    let top = series_max(a.iter().chain(b.iter()))
        .unwrap_or(0.0)
        .max(floor);
    let max = nice_max(top);
    (path(a, max), path(b, max))
}

fn card(widget: Widget, title: &'static str) -> CardView {
    CardView {
        widget,
        title,
        value: String::new(),
        detail: String::new(),
        graph: String::new(),
        graph2: String::new(),
        show_graph: false,
    }
}

fn cpu_card(st: &State) -> CardView {
    let s = &st.snapshot;
    let mut c = card(Widget::Cpu, "CPU");
    c.value = match s.cpu.temp_c {
        Some(t) => format!("{}  ·  {}", pct(s.cpu.usage), temp(Some(t))),
        None => pct(s.cpu.usage),
    };
    let cores: Vec<String> = s
        .cpu
        .cores
        .iter()
        .map(|k| k.usage.map_or("–".into(), |u| format!("{u:.0}")))
        .collect();
    let freqs: Vec<f32> = s
        .cpu
        .cores
        .iter()
        .filter_map(|k| k.freq_mhz.map(|f| f as f32))
        .collect();
    let freq = (!freqs.is_empty()).then(|| freqs.iter().sum::<f32>() / freqs.len() as f32);
    c.detail = if cores.is_empty() {
        format!("Núcleos: {ND}")
    } else {
        format!(
            "{} núcleos: {} %  ·  {}",
            cores.len(),
            cores.join(" · "),
            mhz(freq)
        )
    };
    c.graph = path(&st.history.cpu, 100.0);
    c.show_graph = true;
    c
}

fn memory_card(st: &State) -> CardView {
    let m = &st.snapshot.memory;
    let mut c = card(Widget::Memory, "Memoria");
    let used_pct = match (m.used, m.total) {
        (Some(u), Some(t)) if t > 0 => Some(u as f32 / t as f32 * 100.0),
        _ => None,
    };
    c.value = format!("{}  ·  {}", bytes(m.used), pct(used_pct));
    c.detail = format!(
        "de {}  ·  disponible {}  ·  swap {} / {}",
        bytes(m.total),
        bytes(m.available),
        bytes(m.swap_used),
        bytes(m.swap_total)
    );
    c.graph = path(&st.history.memory, 100.0);
    c.show_graph = true;
    c
}

fn gpu_card(st: &State) -> CardView {
    let gpus = &st.snapshot.gpus;
    let mut c = card(Widget::Gpu, "GPU");
    c.show_graph = true;
    c.graph = path(&st.history.gpu, 100.0);
    let Some(g) = gpus.first() else {
        c.value = ND.into();
        c.detail = "No se detectó ninguna GPU compatible".into();
        return c;
    };
    if g.power == GpuPower::Suspended {
        c.value = "en reposo".into();
        c.detail = format!("{}  ·  no se consulta para no despertarla", g.name);
        return c;
    }
    c.value = match g.temp_c {
        Some(t) => format!("{}  ·  {}", pct(g.usage), temp(Some(t))),
        None => pct(g.usage),
    };
    let mut parts = vec![g.name.clone()];
    if g.vram_total.is_some_and(|t| t > 0) {
        parts.push(format!(
            "VRAM {} / {}",
            bytes(g.vram_used),
            bytes(g.vram_total)
        ));
    }
    if g.shared_used.is_some() {
        parts.push(format!("compartida {}", bytes(g.shared_used)));
    }
    if g.freq_mhz.is_some() {
        parts.push(mhz(g.freq_mhz.map(|f| f as f32)));
    }
    if let Some(r) = g.fan_rpm {
        parts.push(format!("{r} RPM"));
    }
    for o in &gpus[1..] {
        parts.push(format!(
            "{}: {}{}",
            o.name,
            if o.power == GpuPower::Suspended {
                "en reposo".to_owned()
            } else {
                pct(o.usage)
            },
            o.temp_c
                .map_or(String::new(), |t| format!(" {}", temp(Some(t))))
        ));
    }
    c.detail = parts.join("  ·  ");
    c
}

fn thermal_card(st: &State) -> CardView {
    let s = &st.snapshot;
    let mut c = card(Widget::Thermal, "Temperaturas");
    c.value = match s.cpu.temp_c {
        Some(t) => format!("CPU {}", temp(Some(t))),
        None if s.thermal.sensors.is_empty() && s.thermal.fans.is_empty() => ND.into(),
        None => "CPU N/D".into(),
    };
    let mut parts: Vec<String> = s
        .thermal
        .sensors
        .iter()
        .filter(|t| t.kind != TempKind::Cpu)
        .map(|t| format!("{} {}", t.label, temp(t.temp_c)))
        .collect();
    parts.extend(s.thermal.fans.iter().map(|f| {
        format!(
            "{} {}",
            f.label,
            f.rpm.map_or(ND.into(), |r| format!("{r} RPM"))
        )
    }));
    c.detail = if parts.is_empty() {
        "Sin otros sensores expuestos por el sistema".into()
    } else {
        parts.join("  ·  ")
    };
    c.graph = path(
        &st.history.cpu_temp,
        nice_max(
            series_max(st.history.cpu_temp.iter())
                .unwrap_or(0.0)
                .max(60.0),
        ),
    );
    c.show_graph = true;
    c
}

fn disk_card(st: &State) -> CardView {
    let d = &st.snapshot.disk;
    let mut c = card(Widget::Disk, "Disco");
    c.value = format!("↓ {}   ↑ {}", rate(d.read_bps), rate(d.write_bps));
    c.detail = "lectura / escritura".into();
    (c.graph, c.graph2) = paths2(&st.history.disk_read, &st.history.disk_write, 1_048_576.0);
    c.show_graph = true;
    c
}

fn net_card(st: &State) -> CardView {
    let n = &st.snapshot.net;
    let mut c = card(Widget::Network, "Red");
    c.value = format!("↓ {}   ↑ {}", rate(n.down_bps), rate(n.up_bps));
    c.detail = "bajada / subida".into();
    (c.graph, c.graph2) = paths2(&st.history.net_down, &st.history.net_up, 102_400.0);
    c.show_graph = true;
    c
}

fn ping_card(st: &State) -> CardView {
    let p = &st.snapshot.ping;
    let mut c = card(Widget::Ping, "Ping");
    c.value = p.first().map_or(ND.into(), |h| ms(h.latency_ms));
    c.detail = if p.is_empty() {
        "Sin hosts configurados".into()
    } else {
        p.iter()
            .map(|h| {
                format!(
                    "{} {} · jitter {} · pérdida {}",
                    h.host,
                    ms(h.latency_ms),
                    ms(h.jitter_ms),
                    pct(h.loss_pct)
                )
            })
            .collect::<Vec<_>>()
            .join("   ")
    };
    let top = series_max(st.history.ping.iter()).unwrap_or(0.0).max(20.0);
    c.graph = path(&st.history.ping, nice_max(top));
    c.show_graph = true;
    c
}

fn fps_card(st: &State) -> CardView {
    let mut c = card(Widget::Fps, "FPS de Atalaya");
    c.value = st
        .snapshot
        .fps
        .app
        .map_or(ND.into(), |f| format!("{f:.1} FPS"));
    c.detail = "Redibujos por segundo de la ventana: uno por cada actualización de datos".into();
    c
}

fn game_card(st: &State, hint: &str) -> CardView {
    let f = &st.snapshot.fps;
    let mut c = card(Widget::GameFps, "FPS de un juego");
    match (f.game, f.game_name.as_deref()) {
        (Some(v), Some(n)) => {
            c.value = format!("{v:.0} FPS");
            c.detail = n.to_owned();
        }
        _ => {
            c.value = ND.into();
            c.detail = hint.to_owned();
        }
    }
    c.graph = path(
        &st.history.game_fps,
        nice_max(
            series_max(st.history.game_fps.iter())
                .unwrap_or(0.0)
                .max(60.0),
        ),
    );
    c.show_graph = true;
    c
}

fn self_card(st: &State) -> CardView {
    let s = &st.snapshot.self_stat;
    let mut c = card(Widget::SelfDiag, "Autodiagnóstico");
    c.value = format!(
        "{}  ·  {}",
        s.cpu_pct.map_or(ND.into(), |p| format!("{p:.2} %")),
        bytes(s.ram_bytes)
    );
    c.detail =
        "CPU de Atalaya (% de un núcleo) y su RAM (PSS en Linux, memoria privada en Windows)"
            .into();
    c
}

/// Tarjetas de los widgets activos, en el orden del panel.
pub fn build_cards(st: &State, enabled: impl Fn(Widget) -> bool, hint: &str) -> Vec<CardView> {
    Widget::ALL
        .into_iter()
        .filter(|w| enabled(*w))
        .map(|w| match w {
            Widget::Cpu => cpu_card(st),
            Widget::Memory => memory_card(st),
            Widget::Gpu => gpu_card(st),
            Widget::Thermal => thermal_card(st),
            Widget::Disk => disk_card(st),
            Widget::Network => net_card(st),
            Widget::Ping => ping_card(st),
            Widget::Fps => fps_card(st),
            Widget::GameFps => game_card(st, hint),
            Widget::SelfDiag => self_card(st),
        })
        .collect()
}

/// Línea del modo compacto: solo lo esencial (CPU, RAM, GPU, temperatura y ping).
pub fn compact_line(st: &State, enabled: impl Fn(Widget) -> bool) -> String {
    let s = &st.snapshot;
    let mut parts = Vec::new();
    if enabled(Widget::Cpu) {
        let t = s
            .cpu
            .temp_c
            .map_or(String::new(), |t| format!(" {}", temp(Some(t))));
        parts.push(format!("CPU {}{t}", pct(s.cpu.usage)));
    }
    if enabled(Widget::Memory) {
        let p = match (s.memory.used, s.memory.total) {
            (Some(u), Some(t)) if t > 0 => Some(u as f32 / t as f32 * 100.0),
            _ => None,
        };
        parts.push(format!("RAM {}", pct(p)));
    }
    if enabled(Widget::Gpu) {
        parts.push(match s.gpus.first() {
            Some(g) if g.power == GpuPower::Suspended => "GPU reposo".to_owned(),
            Some(g) => format!("GPU {}", pct(g.usage)),
            None => format!("GPU {ND}"),
        });
    }
    if enabled(Widget::Ping) {
        parts.push(format!(
            "Ping {}",
            ms(s.ping.first().and_then(|h| h.latency_ms))
        ));
    }
    if parts.is_empty() {
        "Sin widgets activos".into()
    } else {
        parts.join("   ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atalaya_core::{Gpu, PingHost, Snapshot, SourceId, SourceSet};

    fn state_with_data() -> State {
        let mut snap = Snapshot::default();
        snap.cpu.usage = Some(12.4);
        snap.cpu.temp_c = Some(45.2);
        snap.cpu.cores = vec![Default::default(); 2];
        snap.cpu.cores[0].usage = Some(10.0);
        snap.memory.total = Some(8 << 30);
        snap.memory.used = Some(3 << 30);
        snap.memory.available = Some(5 << 30);
        snap.gpus.push(Gpu {
            name: "Radeon".into(),
            usage: Some(8.0),
            temp_c: Some(37.0),
            ..Default::default()
        });
        snap.ping.push(PingHost {
            host: "1.1.1.1".into(),
            latency_ms: Some(12.3),
            jitter_ms: Some(2.0),
            loss_pct: Some(0.0),
        });
        let mut st = State::default();
        let mut all = SourceSet::EMPTY;
        for id in SourceId::ALL {
            all.insert(id);
        }
        st.history.record(all, &snap);
        st.snapshot = snap;
        st
    }

    #[test]
    fn formats_values_and_nd() {
        assert_eq!(bytes(Some(512 << 20)), "512 MB");
        assert_eq!(bytes(Some(3 << 30)), "3.0 GB");
        assert_eq!(bytes(None), "N/D");
        assert_eq!(rate(Some(2_097_152.0)), "2.0 MB/s");
        assert_eq!(rate(Some(51_200.0)), "50 KB/s");
        assert_eq!(ms(Some(3.2)), "3.2 ms");
        assert_eq!(ms(Some(120.0)), "120 ms");
        assert_eq!(pct(None), "N/D");
    }

    #[test]
    fn builds_only_enabled_widgets_in_order() {
        let st = state_with_data();
        let cards = build_cards(&st, |w| matches!(w, Widget::Ping | Widget::Cpu), "");
        let titles: Vec<&str> = cards.iter().map(|c| c.title).collect();
        assert_eq!(titles, ["CPU", "Ping"]);
        assert!(cards[0].value.starts_with("12 %"));
        assert!(cards[0].value.contains("45 °C"));
        assert!(cards[0].detail.contains("10 · –"), "{}", cards[0].detail);
        assert_eq!(cards[1].value, "12 ms");
        assert!(cards[1].detail.contains("1.1.1.1"));
        assert!(!cards[0].graph.is_empty());
    }

    #[test]
    fn missing_data_is_nd_and_has_no_line() {
        let st = State::default();
        let cards = build_cards(&st, |_| true, "pista");
        for c in &cards {
            assert!(!c.value.is_empty(), "{}", c.title);
        }
        let gpu = cards.iter().find(|c| c.widget == Widget::Gpu).unwrap();
        assert_eq!(gpu.value, "N/D");
        let game = cards.iter().find(|c| c.widget == Widget::GameFps).unwrap();
        assert_eq!(
            (game.value.as_str(), game.detail.as_str()),
            ("N/D", "pista")
        );
        assert!(game.graph.is_empty(), "sin datos no se dibuja nada");
        assert_eq!(
            cards
                .iter()
                .find(|c| c.widget == Widget::Cpu)
                .unwrap()
                .value,
            "N/D"
        );
    }

    #[test]
    fn suspended_gpu_says_so() {
        let mut st = state_with_data();
        st.snapshot.gpus[0].power = GpuPower::Suspended;
        let c = gpu_card(&st);
        assert_eq!(c.value, "en reposo");
        assert!(compact_line(&st, |w| w == Widget::Gpu).contains("reposo"));
    }

    #[test]
    fn compact_line_shows_only_essentials() {
        let st = state_with_data();
        let l = compact_line(&st, |_| true);
        assert_eq!(l, "CPU 12 % 45 °C   RAM 38 %   GPU 8 %   Ping 12 ms");
        assert_eq!(compact_line(&st, |_| false), "Sin widgets activos");
        assert!(!compact_line(&st, |w| w == Widget::Disk).contains("Disco"));
    }

    /// Mide cuánto cuesta preparar las tarjetas con historiales llenos.
    /// `cargo test --release -p atalaya view::tests::bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_build_cards() {
        let mut st = state_with_data();
        let mut all = SourceSet::EMPTY;
        for id in SourceId::ALL {
            all.insert(id);
        }
        let snap = st.snapshot.clone();
        for i in 0..HISTORY_LEN {
            let mut s = snap.clone();
            s.cpu.usage = Some((i % 100) as f32);
            s.net.down_bps = Some(i as f64 * 1000.0);
            s.net.up_bps = Some(i as f64 * 500.0);
            s.disk.read_bps = Some(i as f64 * 10_000.0);
            s.disk.write_bps = Some(i as f64 * 5_000.0);
            s.ping[0].latency_ms = Some(10.0 + (i % 30) as f32);
            st.history.record(all, &s);
        }
        let n = 2000;
        let t = std::time::Instant::now();
        let mut bytes = 0;
        for _ in 0..n {
            let cards = build_cards(&st, |_| true, "");
            bytes = cards
                .iter()
                .map(|c| c.graph.len() + c.graph2.len())
                .sum::<usize>();
            std::hint::black_box(&cards);
        }
        let per = t.elapsed().as_secs_f64() * 1e6 / n as f64;
        eprintln!("build_cards (10 tarjetas, historial lleno): {per:.0} µs por llamada; {bytes} bytes de gráficos");
    }
}

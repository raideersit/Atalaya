use atalaya_core::{Collector, Config, FrameCounter, GpuPower, Mode, Snapshot, SourceId};
use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, SharedString};

slint::include_modules!();

/// Texto provisional de la Fase 2. Un valor ausente se muestra como "N/D", nunca como 0.
fn render(s: &Snapshot) -> String {
    let pct = |v: Option<f32>| v.map_or("N/D".to_owned(), |x| format!("{x:.0} %"));
    let mb = |v: Option<u64>| v.map_or("N/D".to_owned(), |x| format!("{} MB", x >> 20));
    let rate = |v: Option<f64>| {
        v.map_or("N/D".to_owned(), |x| {
            if x >= 1_048_576.0 {
                format!("{:.1} MB/s", x / 1_048_576.0)
            } else {
                format!("{:.0} KB/s", x / 1024.0)
            }
        })
    };
    let freq = {
        let f: Vec<u32> = s.cpu.cores.iter().filter_map(|c| c.freq_mhz).collect();
        if f.is_empty() {
            "N/D".to_owned()
        } else {
            format!("{} MHz", f.iter().sum::<u32>() / f.len() as u32)
        }
    };
    let temp = |v: Option<f32>| v.map_or("N/D".to_owned(), |x| format!("{x:.0} °C"));
    let cores: Vec<String> = s.cpu.cores.iter().map(|c| pct(c.usage)).collect();
    let gpus: String = s
        .gpus
        .iter()
        .map(|g| {
            if g.power == GpuPower::Suspended {
                return format!("\nGPU {}: en reposo", g.name);
            }
            let mem = match (g.vram_used, g.vram_total) {
                (Some(u), Some(t)) => format!("VRAM {} / {}", mb(Some(u)), mb(Some(t))),
                _ => "VRAM N/D".to_owned(),
            };
            let shared = match g.shared_used {
                Some(u) => format!("  compartida {}", mb(Some(u))),
                None => String::new(),
            };
            format!(
                "\nGPU {}: {}  {mem}{shared}  {}  {}",
                g.name,
                pct(g.usage),
                temp(g.temp_c),
                g.freq_mhz.map_or("N/D".to_owned(), |f| format!("{f} MHz")),
            )
        })
        .collect();
    let others: Vec<String> = s
        .thermal
        .sensors
        .iter()
        .filter(|t| t.kind != atalaya_core::TempKind::Cpu)
        .map(|t| format!("{} {}", t.label, temp(t.temp_c)))
        .chain(s.thermal.fans.iter().map(|f| {
            format!(
                "{} {}",
                f.label,
                f.rpm.map_or("N/D".to_owned(), |r| format!("{r} RPM"))
            )
        }))
        .collect();
    let ms = |v: Option<f32>| v.map_or("N/D".to_owned(), |x| format!("{x:.0} ms"));
    let ping: Vec<String> = s
        .ping
        .iter()
        .map(|p| {
            format!(
                "{} {} (jitter {}, pérdida {})",
                p.host,
                ms(p.latency_ms),
                ms(p.jitter_ms),
                p.loss_pct.map_or("N/D".to_owned(), |x| format!("{x:.0} %"))
            )
        })
        .collect();
    let fps = |v: Option<f32>| v.map_or("N/D".to_owned(), |x| format!("{x:.1}"));
    let game = match (s.fps.game, s.fps.game_name.as_deref()) {
        (Some(f), Some(n)) => format!("  juego {n}: {f:.0} FPS"),
        _ => String::new(),
    };
    format!(
        "CPU {}  ({freq} media, {})\nNúcleos: {}\nRAM {} / {}  (disponible {})\nSwap {} / {}\nDisco  lectura {}  escritura {}\nRed  bajada {}  subida {}{gpus}\nSensores: {}\nPing: {}\nFPS Atalaya {}{game}",
        pct(s.cpu.usage),
        temp(s.cpu.temp_c),
        if cores.is_empty() { "N/D".to_owned() } else { cores.join("  ") },
        mb(s.memory.used),
        mb(s.memory.total),
        mb(s.memory.available),
        mb(s.memory.swap_used),
        mb(s.memory.swap_total),
        rate(s.disk.read_bps),
        rate(s.disk.write_bps),
        rate(s.net.down_bps),
        rate(s.net.up_bps),
        if others.is_empty() { "N/D".to_owned() } else { others.join("  ") },
        if ping.is_empty() { "N/D".to_owned() } else { ping.join("  ") },
        fps(s.fps.app),
    )
}

fn main() -> Result<(), slint::PlatformError> {
    // Fuerza el renderizador por software: la UI no debe cargar el driver de la GPU.
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;

    // Solo para medir: `--mode=compact|background` fuerza ese modo. La detección automática de
    // visibilidad (ocultar, minimizar, bandeja) llega con la Fase 5.
    let mode = match std::env::args()
        .find_map(|a| a.strip_prefix("--mode=").map(str::to_owned))
        .as_deref()
    {
        Some("compact") => Mode::Compact,
        Some("background") => Mode::Background,
        _ => Mode::Visible,
    };

    let window = MainWindow::new()?;
    window.set_text(SharedString::from("Detectando sensores…"));

    // FPS propios: el renderizador por software de Slint no avisa de cada cuadro, pero cada
    // cuadro que dibuja responde a un `RedrawRequested` de winit. Se cuentan ahí, sin alterar nada.
    let frames = FrameCounter::default();
    {
        let frames = frames.clone();
        window.window().on_winit_window_event(move |_, event| {
            if matches!(event, WindowEvent::RedrawRequested) {
                frames.tick();
            }
            EventResult::Propagate
        });
    }

    // `--game-fps` activa el módulo opcional de FPS de juegos (apagado por defecto). Hasta que
    // exista la configuración en la interfaz (Fase 5), es la única forma de encenderlo.
    let mut config = Config::default();
    if std::env::args().any(|a| a == "--game-fps") {
        config.get_mut(SourceId::GameFps).enabled = true;
    }
    let mut sources = atalaya_sensors::default_sources(&config);
    sources.push(frames.source());

    // El recolector se despierta solo cuando toca; la interfaz se actualiza solo cuando hay datos nuevos.
    let weak = window.as_weak();
    let _collector = Collector::start(sources, config, mode, move |snap| {
        let text = render(snap);
        let weak = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(w) = weak.upgrade() {
                w.set_text(SharedString::from(text));
            }
        });
    })
    .map_err(|e| slint::PlatformError::Other(e.to_string()))?;

    window.run()
}

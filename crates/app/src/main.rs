//! Atalaya: panel de rendimiento de bajo consumo.
//!
//! La ventana solo recibe datos cuando es visible: minimizada, oculta o tapada, el recolector
//! pasa a segundo plano (sin intervalos pesados) y la interfaz no se actualiza ni se repinta.

mod store;
mod view;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use atalaya_core::{Collector, FrameCounter, Mode, Settings, State, ThemePref, ViewMode, Widget};
use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
use slint::{
    ComponentHandle, LogicalSize, Model, ModelRc, SharedString, Timer, TimerMode, VecModel,
};

slint::include_modules!();

const FULL_SIZE: (f32, f32) = (660.0, 680.0);
/// Si tras pedir un redibujo no llega ningún cuadro en este tiempo, la ventana no se está
/// mostrando (minimizada, tapada o en otro escritorio) aunque el sistema no lo avise.
const STALL: Duration = Duration::from_secs(3);
const COMPACT_SIZE: (f32, f32) = (490.0, 72.0);
/// Bit del modo compacto en la máscara compartida con el hilo recolector (los bits 0..9 son los
/// widgets activos).
const COMPACT_BIT: u32 = 1 << 16;
/// Vista de anillos (en vez de gráficos) y direcciones IP visibles.
const RINGS_BIT: u32 = 1 << 17;
const IPS_BIT: u32 = 1 << 18;

const WIDGET_NAMES: [&str; Widget::COUNT] = [
    "CPU",
    "Memoria",
    "GPU",
    "Temperaturas y ventiladores",
    "Disco",
    "Red",
    "Ping",
    "FPS de Atalaya",
    "FPS de un juego (módulo opcional)",
    "Autodiagnóstico de Atalaya",
];

fn flags_of(s: &Settings) -> u32 {
    let mut f = if s.compact { COMPACT_BIT } else { 0 };
    if s.view == ViewMode::Rings {
        f |= RINGS_BIT;
    }
    if s.show_ips {
        f |= IPS_BIT;
    }
    for w in Widget::ALL {
        if s.widget(w) {
            f |= 1 << w.index();
        }
    }
    f
}

fn debug_events() -> bool {
    std::env::var_os("ATALAYA_DEBUG_EVENTS").is_some()
}

/// Opciones de línea de comandos, pensadas para medir y probar:
/// - `--config RUTA`: usa otro archivo de preferencias (no toca el del usuario).
/// - `--mode=compact|background`: fuerza ese modo (sin guardarlo).
/// - `--settings`: abre el panel de widgets al arrancar (útil para capturas).
/// - `--snapshot=SEGUNDOS:RUTA.ppm`: a los SEGUNDOS guarda una imagen de **su propia ventana** y
///   se cierra. Para documentar y probar la interfaz sin capturar la pantalla (que podría
///   incluir otras ventanas del usuario).
struct Args {
    config: Option<PathBuf>,
    mode: Option<Mode>,
    open_settings: bool,
    snapshot: Option<(u64, PathBuf)>,
}

fn parse_args() -> Args {
    let mut a = Args {
        config: None,
        mode: None,
        open_settings: false,
        snapshot: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        if arg == "--settings" {
            a.open_settings = true;
        } else if arg == "--config" {
            a.config = it.next().map(PathBuf::from);
        } else if let Some(v) = arg.strip_prefix("--snapshot=") {
            a.snapshot = v
                .split_once(':')
                .and_then(|(secs, path)| Some((secs.parse().ok()?, PathBuf::from(path))));
        } else if let Some(m) = arg.strip_prefix("--mode=") {
            a.mode = match m {
                "compact" => Some(Mode::Compact),
                "background" => Some(Mode::Background),
                _ => None,
            };
        }
    }
    a
}

thread_local! {
    /// Estado de la interfaz, accesible desde lo que el recolector manda a este hilo.
    static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) };
}

struct Ui {
    settings: RefCell<Settings>,
    path: Option<PathBuf>,
    flags: Arc<AtomicU32>,
    collector: Collector,
    occluded: Cell<bool>,
    forced_background: bool,
    mode: Cell<Mode>,
    /// Se pidió un redibujo y todavía no llegó (ver `after_update`).
    probe_pending: Cell<bool>,
    /// El sistema dejó de enviar cuadros: la ventana no se está mostrando.
    stalled: Cell<bool>,
    probe_timer: Timer,
    weak: slint::Weak<MainWindow>,
}

impl Ui {
    fn hidden(&self, w: &slint::Window) -> bool {
        self.forced_background
            || self.occluded.get()
            || self.stalled.get()
            || w.is_minimized()
            || w.size().width == 0
    }

    /// Detección de ventana oculta sin ayuda del sistema. Wayland (KDE) no avisa al minimizar:
    /// no llega `Occluded` ni `Resized`, pero el compositor deja de enviar cuadros. Por cada
    /// actualización de datos se pide un redibujo y se arma un plazo; si el cuadro no llega, la
    /// ventana se da por oculta y el recolector pasa a segundo plano. Cualquier cuadro posterior
    /// (por ejemplo, al restaurarla) la reactiva.
    fn after_update(self: &Rc<Self>, win: &MainWindow) {
        if self.probe_pending.replace(true) {
            return;
        }
        win.window().request_redraw();
        let weak = Rc::downgrade(self);
        self.probe_timer
            .start(TimerMode::SingleShot, STALL, move || {
                let Some(ui) = weak.upgrade() else { return };
                if ui.probe_pending.replace(false) {
                    ui.stalled.set(true);
                    if let Some(w) = ui.weak.upgrade() {
                        ui.sync_mode(w.window());
                    }
                }
            });
    }

    /// Llegó un cuadro: la ventana se está mostrando.
    fn frame_arrived(&self, w: &slint::Window) {
        if self.probe_pending.replace(false) {
            self.probe_timer.stop();
        }
        if self.stalled.replace(false) {
            self.sync_mode(w);
        }
    }

    /// Modo del recolector según lo que se ve: oculta → segundo plano; compacta → compacto.
    fn sync_mode(&self, w: &slint::Window) {
        let mode = if self.hidden(w) {
            Mode::Background
        } else if self.settings.borrow().compact {
            Mode::Compact
        } else {
            Mode::Visible
        };
        if mode != self.mode.replace(mode) {
            if debug_events() {
                eprintln!("[atalaya] modo del recolector: {mode:?}");
            }
            self.collector.set_mode(mode);
        }
    }

    fn persist(&self) {
        if let Some(p) = &self.path {
            if let Err(e) = store::save(p, &self.settings.borrow()) {
                eprintln!("atalaya: no se pudo guardar {}: {e}", p.display());
            }
        }
    }

    /// Reconstruye lo que muestra la ventana con el último estado, sin esperar al recolector.
    fn refresh(&self, win: &MainWindow, hint: &str) {
        let f = self.flags.load(Ordering::Relaxed);
        let (cards, line) = self.collector.read(|st| build(st, f, hint));
        apply(win, cards, line);
    }
}

/// Tarjetas (vista completa) o línea (vista compacta) según la máscara de widgets.
fn build(st: &State, f: u32, hint: &str) -> (Vec<view::CardView>, String) {
    let enabled = |w: Widget| f & (1 << w.index()) != 0;
    if f & COMPACT_BIT != 0 {
        (Vec::new(), view::compact_line(st, enabled))
    } else {
        let opts = view::ViewOpts {
            rings: f & RINGS_BIT != 0,
            show_ips: f & IPS_BIT != 0,
        };
        (view::build_cards(st, enabled, hint, opts), String::new())
    }
}

fn to_card(c: view::CardView) -> Card {
    let ring = |i: usize| c.rings.get(i);
    let bar = |i: usize| c.bars.get(i);
    Card {
        id: c.widget.index() as i32,
        title: c.title.into(),
        kind: match c.kind {
            view::Kind::Text => 0,
            view::Kind::Rings => 1,
            view::Kind::Bars => 2,
        },
        value: c.value.clone().into(),
        detail: c.detail.clone().into(),
        graph: c.graph.clone().into(),
        graph2: c.graph2.clone().into(),
        show_graph: c.show_graph,
        ring_a_label: ring(0).map_or("", |r| r.label.as_str()).into(),
        ring_a: ring(0).map_or(-1.0, |r| r.value),
        ring_a_text: ring(0).map_or("", |r| r.text.as_str()).into(),
        ring_a_sub: ring(0).map_or("", |r| r.sub.as_str()).into(),
        has_ring_b: ring(1).is_some(),
        ring_b_label: ring(1).map_or("", |r| r.label.as_str()).into(),
        ring_b: ring(1).map_or(-1.0, |r| r.value),
        ring_b_text: ring(1).map_or("", |r| r.text.as_str()).into(),
        ring_b_sub: ring(1).map_or("", |r| r.sub.as_str()).into(),
        bar_count: c.bars.len() as i32,
        bar1_label: bar(0).map_or("", |b| b.label.as_str()).into(),
        bar1: bar(0).map_or(0.0, |b| b.value),
        bar1_text: bar(0).map_or("", |b| b.text.as_str()).into(),
        bar2_label: bar(1).map_or("", |b| b.label.as_str()).into(),
        bar2: bar(1).map_or(0.0, |b| b.value),
        bar2_text: bar(1).map_or("", |b| b.text.as_str()).into(),
        bar3_label: bar(2).map_or("", |b| b.label.as_str()).into(),
        bar3: bar(2).map_or(0.0, |b| b.value),
        bar3_text: bar(2).map_or("", |b| b.text.as_str()).into(),
    }
}

/// Aplica el resultado en el hilo de la interfaz. Solo toca las filas que cambiaron.
fn apply(w: &MainWindow, cards: Vec<view::CardView>, line: String) {
    w.set_ready(true);
    if w.get_compact() {
        w.set_compact_line(SharedString::from(line));
        return;
    }
    let rows: Vec<Card> = cards.into_iter().map(to_card).collect();
    let model = w.get_cards();
    match model.as_any().downcast_ref::<VecModel<Card>>() {
        Some(vm) if vm.row_count() == rows.len() => {
            for (i, r) in rows.into_iter().enumerate() {
                if vm.row_data(i).as_ref() != Some(&r) {
                    vm.set_row_data(i, r);
                }
            }
        }
        Some(vm) => vm.set_vec(rows),
        None => w.set_cards(ModelRc::new(VecModel::from(rows))),
    }
}

/// Guarda la imagen como PPM (sin dependencias); `magick x.ppm x.png` la convierte.
fn write_ppm(
    path: &std::path::Path,
    img: &slint::SharedPixelBuffer<slint::Rgba8Pixel>,
) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    write!(f, "P6\n{} {}\n255\n", img.width(), img.height())?;
    for p in img.as_slice() {
        f.write_all(&[p.r, p.g, p.b])?;
    }
    f.flush()
}

fn theme_index(t: ThemePref) -> i32 {
    match t {
        ThemePref::System => 0,
        ThemePref::Light => 1,
        ThemePref::Dark => 2,
    }
}

/// Conecta los botones del panel con las preferencias y el recolector.
fn wire(window: &MainWindow, ui: &Rc<Ui>, hint: &str) {
    let weak = window.as_weak();
    let hint = hint.to_owned();
    window.on_toggle_widget({
        let (ui, weak, hint) = (Rc::clone(ui), weak.clone(), hint.clone());
        move |i| {
            let Some(win) = weak.upgrade() else { return };
            let Some(&widget) = Widget::ALL.get(i as usize) else {
                return;
            };
            let on = {
                let mut s = ui.settings.borrow_mut();
                let on = !s.widget(widget);
                s.set_widget(widget, on);
                ui.flags.store(flags_of(&s), Ordering::Relaxed);
                ui.collector.set_config(s.config());
                on
            };
            if let Some(vm) = win
                .get_widget_on()
                .as_any()
                .downcast_ref::<VecModel<bool>>()
            {
                vm.set_row_data(i as usize, on);
            }
            ui.persist();
            ui.refresh(&win, &hint);
        }
    });

    window.on_toggle_view({
        let (ui, weak, hint) = (Rc::clone(ui), weak.clone(), hint.clone());
        move || {
            let Some(win) = weak.upgrade() else { return };
            let rings = {
                let mut s = ui.settings.borrow_mut();
                s.view = match s.view {
                    ViewMode::Rings => ViewMode::Graphs,
                    ViewMode::Graphs => ViewMode::Rings,
                };
                ui.flags.store(flags_of(&s), Ordering::Relaxed);
                s.view == ViewMode::Rings
            };
            win.set_view_rings(rings);
            ui.persist();
            ui.refresh(&win, &hint);
        }
    });

    window.on_toggle_ips({
        let (ui, weak, hint) = (Rc::clone(ui), weak.clone(), hint.clone());
        move || {
            let Some(win) = weak.upgrade() else { return };
            let on = {
                let mut s = ui.settings.borrow_mut();
                s.show_ips = !s.show_ips;
                ui.flags.store(flags_of(&s), Ordering::Relaxed);
                s.show_ips
            };
            win.set_show_ips(on);
            ui.persist();
            ui.refresh(&win, &hint);
        }
    });

    window.on_cycle_theme({
        let (ui, weak) = (Rc::clone(ui), weak.clone());
        move || {
            let Some(win) = weak.upgrade() else { return };
            let next = {
                let mut s = ui.settings.borrow_mut();
                s.theme = match s.theme {
                    ThemePref::System => ThemePref::Light,
                    ThemePref::Light => ThemePref::Dark,
                    ThemePref::Dark => ThemePref::System,
                };
                s.theme
            };
            win.global::<Theme>().set_pref(theme_index(next));
            ui.persist();
        }
    });

    window.on_toggle_compact({
        let (ui, weak, hint) = (Rc::clone(ui), weak.clone(), hint.clone());
        move || {
            let Some(win) = weak.upgrade() else { return };
            let compact = {
                let mut s = ui.settings.borrow_mut();
                s.compact = !s.compact;
                ui.flags.store(flags_of(&s), Ordering::Relaxed);
                s.compact
            };
            win.set_compact(compact);
            let (w, h) = if compact { COMPACT_SIZE } else { FULL_SIZE };
            win.window().set_size(LogicalSize::new(w, h));
            ui.sync_mode(win.window());
            ui.persist();
            ui.refresh(&win, &hint);
        }
    });
}

fn main() -> Result<(), slint::PlatformError> {
    // Fuerza el renderizador por software: la UI no debe cargar el driver de la GPU.
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;

    // Identificador de la aplicación (Wayland/X11): enlaza la ventana con `atalaya.desktop`, de donde
    // el escritorio toma el icono y el nombre. Sin esto la barra de título muestra un icono genérico.
    slint::set_xdg_app_id("atalaya")?;

    let args = parse_args();
    let path = args.config.clone().or_else(store::default_path);
    let mut settings = path.as_deref().map(store::load).unwrap_or_default();
    if args.mode == Some(Mode::Compact) {
        settings.compact = true;
    }

    let window = MainWindow::new()?;
    window
        .global::<Theme>()
        .set_pref(theme_index(settings.theme));
    window.set_compact(settings.compact);
    window.set_view_rings(settings.view == ViewMode::Rings);
    window.set_show_ips(settings.show_ips);
    window.set_settings_open(args.open_settings);
    window.set_widget_names(ModelRc::new(VecModel::from(
        WIDGET_NAMES.map(SharedString::from).to_vec(),
    )));
    window.set_widget_on(ModelRc::new(VecModel::from(
        Widget::ALL.map(|w| settings.widget(w)).to_vec(),
    )));
    let (w, h) = if settings.compact {
        COMPACT_SIZE
    } else {
        FULL_SIZE
    };
    window.window().set_size(LogicalSize::new(w, h));

    // FPS propios: el renderizador por software de Slint no avisa de cada cuadro, pero cada
    // cuadro que dibuja responde a un `RedrawRequested` de winit. Se cuentan ahí.
    let frames = FrameCounter::default();
    let hint = atalaya_sensors::game_fps_setup_hint();
    let config = settings.config();
    let mut sources = atalaya_sensors::default_sources(&config);
    sources.push(frames.source());

    let flags = Arc::new(AtomicU32::new(flags_of(&settings)));
    let weak = window.as_weak();
    let initial_mode = if args.mode == Some(Mode::Background) {
        Mode::Background
    } else if settings.compact {
        Mode::Compact
    } else {
        Mode::Visible
    };
    let collector = {
        let (flags, weak, hint) = (Arc::clone(&flags), weak.clone(), hint.clone());
        // Se llama desde el hilo recolector con el candado tomado: solo prepara textos y gráficos
        // (barato) y los envía a la interfaz.
        Collector::start(sources, config, initial_mode, move |st| {
            let (cards, line) = build(st, flags.load(Ordering::Relaxed), &hint);
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak.upgrade() {
                    apply(&w, cards, line);
                    UI.with(|u| {
                        if let Some(ui) = u.borrow().as_ref() {
                            ui.after_update(&w);
                        }
                    });
                }
            });
        })
        .map_err(|e| slint::PlatformError::Other(e.to_string()))?
    };

    let ui = Rc::new(Ui {
        settings: RefCell::new(settings),
        path,
        flags,
        collector,
        occluded: Cell::new(false),
        forced_background: args.mode == Some(Mode::Background),
        mode: Cell::new(initial_mode),
        probe_pending: Cell::new(false),
        stalled: Cell::new(false),
        probe_timer: Timer::default(),
        weak: weak.clone(),
    });
    UI.with(|u| *u.borrow_mut() = Some(Rc::clone(&ui)));

    wire(&window, &ui, &hint);

    if let Some((secs, path)) = args.snapshot.clone() {
        let weak = window.as_weak();
        Timer::single_shot(Duration::from_secs(secs), move || {
            if let Some(w) = weak.upgrade() {
                match w.window().take_snapshot() {
                    Ok(img) => {
                        if let Err(e) = write_ppm(&path, &img) {
                            eprintln!("atalaya: no se pudo guardar la imagen: {e}");
                        }
                    }
                    Err(e) => eprintln!("atalaya: no se pudo capturar la ventana: {e}"),
                }
            }
            let _ = slint::quit_event_loop();
        });
    }

    // Visibilidad: lo que no se ve no se actualiza ni se muestrea con intervalos de panel.
    window.window().on_winit_window_event({
        let ui = Rc::clone(&ui);
        move |w, event| {
            if debug_events() && !matches!(event, WindowEvent::CursorMoved { .. }) {
                eprintln!("[atalaya] evento: {event:?}");
            }
            match event {
                WindowEvent::RedrawRequested => {
                    frames.tick();
                    ui.frame_arrived(w);
                }
                WindowEvent::Occluded(o) => {
                    ui.occluded.set(*o);
                    ui.sync_mode(w);
                }
                // Este gancho corre ANTES de que Slint actualice el tamaño y el estado de minimizado
                // (en Windows eso dejaba el modo un evento atrasado: no pasaba a segundo plano al
                // minimizar o no volvía al restaurar). Se reevalúa tras procesar el evento.
                WindowEvent::Resized(_) | WindowEvent::Focused(_) => {
                    ui.sync_mode(w);
                    let ui = Rc::clone(&ui);
                    slint::Timer::single_shot(Duration::ZERO, move || {
                        if let Some(win) = ui.weak.upgrade() {
                            ui.sync_mode(win.window());
                        }
                    });
                }
                _ => {}
            }
            EventResult::Propagate
        }
    });

    window.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Interfaz con un recolector sin fuentes (no muestrea nada) y preferencias en un archivo
    /// temporal.
    fn setup(tag: &str) -> (MainWindow, Rc<Ui>, PathBuf) {
        i_slint_backend_testing::init_no_event_loop();
        let path =
            std::env::temp_dir().join(format!("atalaya-ui-{tag}-{}.toml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let settings = Settings::default();
        let window = MainWindow::new().unwrap();
        window
            .window()
            .set_size(LogicalSize::new(FULL_SIZE.0, FULL_SIZE.1));
        window.set_widget_on(ModelRc::new(VecModel::from(
            Widget::ALL.map(|w| settings.widget(w)).to_vec(),
        )));
        let flags = Arc::new(AtomicU32::new(flags_of(&settings)));
        let collector =
            Collector::start(Vec::new(), settings.config(), Mode::Visible, |_| {}).unwrap();
        let ui = Rc::new(Ui {
            settings: RefCell::new(settings),
            path: Some(path.clone()),
            flags,
            collector,
            occluded: Cell::new(false),
            forced_background: false,
            mode: Cell::new(Mode::Visible),
            probe_pending: Cell::new(false),
            stalled: Cell::new(false),
            probe_timer: Timer::default(),
            weak: window.as_weak(),
        });
        wire(&window, &ui, "pista");
        (window, ui, path)
    }

    #[test]
    fn toggling_a_widget_updates_flags_model_and_file() {
        let (win, ui, path) = setup("toggle");
        let disk = Widget::Disk.index();
        assert_ne!(ui.flags.load(Ordering::Relaxed) & (1 << disk), 0);
        win.invoke_toggle_widget(disk as i32);
        assert_eq!(
            ui.flags.load(Ordering::Relaxed) & (1 << disk),
            0,
            "máscara compartida"
        );
        assert!(
            !win.get_widget_on().row_data(disk).unwrap(),
            "interruptor de la interfaz"
        );
        let saved = store::load(&path);
        assert!(!saved.widget(Widget::Disk), "guardado en el archivo");
        assert!(saved.widget(Widget::Cpu));

        // Encender el módulo opcional de FPS de juegos.
        win.invoke_toggle_widget(Widget::GameFps.index() as i32);
        assert!(store::load(&path).widget(Widget::GameFps));
        // Un índice fuera de rango no hace nada ni falla.
        win.invoke_toggle_widget(99);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn theme_cycles_and_is_saved() {
        let (win, _ui, path) = setup("theme");
        assert_eq!(win.global::<Theme>().get_pref(), 0);
        win.invoke_cycle_theme();
        assert_eq!(win.global::<Theme>().get_pref(), 1);
        assert_eq!(store::load(&path).theme, ThemePref::Light);
        win.invoke_cycle_theme();
        win.invoke_cycle_theme();
        assert_eq!(win.global::<Theme>().get_pref(), 0);
        assert_eq!(store::load(&path).theme, ThemePref::System);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn compact_switches_size_mode_and_flag() {
        let (win, ui, path) = setup("compact");
        win.invoke_toggle_compact();
        assert!(win.get_compact());
        assert_eq!(ui.mode.get(), Mode::Compact);
        assert_ne!(ui.flags.load(Ordering::Relaxed) & COMPACT_BIT, 0);
        assert!(store::load(&path).compact);
        assert_eq!(win.window().size().width, COMPACT_SIZE.0 as u32);
        win.invoke_toggle_compact();
        assert_eq!(ui.mode.get(), Mode::Visible);
        assert_eq!(win.window().size().height, FULL_SIZE.1 as u32);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn hidden_window_pauses_and_a_frame_resumes() {
        let (win, ui, path) = setup("hidden");
        // El sistema avisa (Windows, macOS): ventana tapada.
        ui.occluded.set(true);
        ui.sync_mode(win.window());
        assert_eq!(ui.mode.get(), Mode::Background);
        ui.occluded.set(false);
        ui.sync_mode(win.window());
        assert_eq!(ui.mode.get(), Mode::Visible);

        // El sistema no avisa (Wayland): se pidió un redibujo y no llegó.
        ui.after_update(&win);
        assert!(ui.probe_pending.get());
        ui.stalled.set(true);
        ui.probe_pending.set(false);
        ui.sync_mode(win.window());
        assert_eq!(ui.mode.get(), Mode::Background);
        // Llega un cuadro: vuelve a mostrarse.
        ui.frame_arrived(win.window());
        assert!(!ui.stalled.get());
        assert_eq!(ui.mode.get(), Mode::Visible);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_frame_that_arrives_in_time_cancels_the_probe() {
        let (win, ui, path) = setup("probe");
        ui.after_update(&win);
        assert!(ui.probe_pending.get());
        ui.frame_arrived(win.window());
        assert!(!ui.probe_pending.get());
        assert!(!ui.stalled.get());
        assert_eq!(ui.mode.get(), Mode::Visible);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn view_and_ip_switches_update_flags_window_and_file() {
        let (win, ui, path) = setup("view");
        // Por defecto: anillos y direcciones visibles.
        assert_ne!(ui.flags.load(Ordering::Relaxed) & RINGS_BIT, 0);
        assert_ne!(ui.flags.load(Ordering::Relaxed) & IPS_BIT, 0);
        win.invoke_toggle_view();
        assert_eq!(
            ui.flags.load(Ordering::Relaxed) & RINGS_BIT,
            0,
            "máscara compartida"
        );
        assert!(!win.get_view_rings());
        assert_eq!(store::load(&path).view, ViewMode::Graphs, "guardado");
        win.invoke_toggle_ips();
        assert_eq!(ui.flags.load(Ordering::Relaxed) & IPS_BIT, 0);
        assert!(!win.get_show_ips());
        assert!(!store::load(&path).show_ips);
        win.invoke_toggle_view();
        assert!(win.get_view_rings());
        assert_eq!(store::load(&path).view, ViewMode::Rings);
        let _ = std::fs::remove_file(&path);
    }
}

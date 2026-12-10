//! Preferencias del usuario: tema, widgets activos, modo compacto y hosts de ping.
//!
//! Se guardan en un TOML mínimo (docs/ARQUITECTURA.md §5.4) que se escribe **solo cuando el
//! usuario cambia algo**. El lector es propio y deliberadamente pequeño (sin la crate `toml`):
//! entiende comentarios, `clave = true|false|"texto"|["a", "b"]` y la sección `[widgets]`.
//! Lo que no reconoce lo ignora, así un archivo editado a mano o de otra versión nunca impide
//! arrancar.

use std::fmt::Write as _;
use std::net::IpAddr;

use crate::{Config, SourceId};

/// Máximo de hosts de ping: cada uno cuesta un paquete cada 5 s.
pub const MAX_PING_HOSTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePref {
    /// Sigue el tema del sistema.
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePref {
    pub const fn key(self) -> &'static str {
        match self {
            ThemePref::System => "system",
            ThemePref::Light => "light",
            ThemePref::Dark => "dark",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "system" => ThemePref::System,
            "light" => ThemePref::Light,
            "dark" => ThemePref::Dark,
            _ => return None,
        })
    }
}

/// Cómo se dibujan las tarjetas: anillos con el valor actual, o gráficos con el historial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    Rings,
    Graphs,
}

impl ViewMode {
    pub const fn key(self) -> &'static str {
        match self {
            ViewMode::Rings => "rings",
            ViewMode::Graphs => "graphs",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "rings" => Some(ViewMode::Rings),
            "graphs" => Some(ViewMode::Graphs),
            _ => None,
        }
    }
}

/// Un widget del panel. Cada uno enciende las fuentes que necesita: lo que está apagado no se
/// consulta (CLAUDE.md, presupuesto).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Widget {
    Cpu,
    Memory,
    Gpu,
    Thermal,
    Disk,
    Network,
    Ping,
    /// FPS de la propia interfaz.
    Fps,
    /// FPS de un juego en ejecución (módulo opcional, apagado por defecto).
    GameFps,
    /// Consumo propio de Atalaya (CPU y RAM): el autodiagnóstico de la regla técnica 7.
    SelfDiag,
}

impl Widget {
    pub const COUNT: usize = 10;
    pub const ALL: [Widget; Self::COUNT] = [
        Widget::Cpu,
        Widget::Memory,
        Widget::Gpu,
        Widget::Thermal,
        Widget::Disk,
        Widget::Network,
        Widget::Ping,
        Widget::Fps,
        Widget::GameFps,
        Widget::SelfDiag,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn key(self) -> &'static str {
        match self {
            Widget::Cpu => "cpu",
            Widget::Memory => "memory",
            Widget::Gpu => "gpu",
            Widget::Thermal => "thermal",
            Widget::Disk => "disk",
            Widget::Network => "network",
            Widget::Ping => "ping",
            Widget::Fps => "fps",
            Widget::GameFps => "game_fps",
            Widget::SelfDiag => "self_diag",
        }
    }

    /// Fuentes que el widget necesita.
    pub const fn sources(self) -> &'static [SourceId] {
        match self {
            Widget::Cpu => &[SourceId::Cpu, SourceId::CpuCores],
            Widget::Memory => &[SourceId::Memory],
            Widget::Gpu => &[SourceId::Gpu],
            Widget::Thermal => &[SourceId::Thermal],
            Widget::Disk => &[SourceId::Disk, SourceId::DiskSpace],
            Widget::Network => &[SourceId::Network, SourceId::NetInfo],
            Widget::Ping => &[SourceId::Ping],
            Widget::Fps => &[SourceId::AppFps],
            Widget::GameFps => &[SourceId::GameFps],
            Widget::SelfDiag => &[SourceId::SelfStat],
        }
    }

    fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.key() == k)
    }

    /// Valor inicial: todo encendido salvo el módulo de FPS de juegos y el autodiagnóstico.
    const fn default_on(self) -> bool {
        !matches!(self, Widget::GameFps | Widget::SelfDiag)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub theme: ThemePref,
    pub view: ViewMode,
    /// Mostrar las direcciones IP en la tarjeta de red (conviene ocultarlas al compartir capturas).
    pub show_ips: bool,
    /// Vista compacta: un widget pequeño con lo esencial y muestreo de 5 s.
    pub compact: bool,
    widgets: [bool; Widget::COUNT],
    pub ping_hosts: Vec<IpAddr>,
}

impl Default for Settings {
    fn default() -> Self {
        let mut widgets = [false; Widget::COUNT];
        for w in Widget::ALL {
            widgets[w.index()] = w.default_on();
        }
        Self {
            theme: ThemePref::System,
            view: ViewMode::Rings,
            show_ips: true,
            compact: false,
            widgets,
            ping_hosts: Config::default().ping_hosts,
        }
    }
}

impl Settings {
    pub fn widget(&self, w: Widget) -> bool {
        self.widgets[w.index()]
    }

    pub fn set_widget(&mut self, w: Widget, on: bool) {
        self.widgets[w.index()] = on;
    }

    /// Configuración del recolector: una fuente queda activa si algún widget que la usa lo está.
    pub fn apply(&self, config: &mut Config) {
        for id in SourceId::ALL {
            let on = Widget::ALL
                .into_iter()
                .any(|w| self.widget(w) && w.sources().contains(&id));
            config.get_mut(id).enabled = on;
        }
        config.ping_hosts.clone_from(&self.ping_hosts);
    }

    pub fn config(&self) -> Config {
        let mut c = Config::default();
        self.apply(&mut c);
        c
    }

    pub fn to_toml(&self) -> String {
        let mut s = String::from(
            "# Preferencias de Atalaya. Se reescribe solo cuando cambias algo en el panel.\n",
        );
        let _ = writeln!(
            s,
            "theme = \"{}\"   # system | light | dark",
            self.theme.key()
        );
        let _ = writeln!(s, "view = \"{}\"   # rings | graphs", self.view.key());
        let _ = writeln!(s, "show_ips = {}", self.show_ips);
        let _ = writeln!(s, "compact = {}", self.compact);
        let hosts: Vec<String> = self.ping_hosts.iter().map(|h| format!("\"{h}\"")).collect();
        let _ = writeln!(s, "ping_hosts = [{}]", hosts.join(", "));
        s.push_str("\n[widgets]\n");
        for w in Widget::ALL {
            let _ = writeln!(s, "{} = {}", w.key(), self.widget(w));
        }
        s
    }

    /// Lector tolerante: parte de los valores por defecto y solo cambia lo que entiende.
    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        let mut section = "";
        for raw in text.lines() {
            let line = strip_comment(raw).trim();
            if line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.trim();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            match (section, key) {
                ("", "theme") => {
                    if let Some(t) = unquote(value).and_then(ThemePref::parse) {
                        out.theme = t;
                    }
                }
                ("", "view") => {
                    if let Some(v) = unquote(value).and_then(ViewMode::parse) {
                        out.view = v;
                    }
                }
                ("", "show_ips") => {
                    if let Some(b) = parse_bool(value) {
                        out.show_ips = b;
                    }
                }
                ("", "compact") => {
                    if let Some(b) = parse_bool(value) {
                        out.compact = b;
                    }
                }
                ("", "ping_hosts") => {
                    if let Some(list) = parse_string_array(value) {
                        out.ping_hosts = list
                            .iter()
                            .filter_map(|h| h.parse::<IpAddr>().ok())
                            .take(MAX_PING_HOSTS)
                            .collect();
                    }
                }
                ("widgets", k) => {
                    if let (Some(w), Some(b)) = (Widget::from_key(k), parse_bool(value)) {
                        out.set_widget(w, b);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// Quita un comentario `# …` que no esté dentro de comillas.
fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            '#' if !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

fn parse_bool(v: &str) -> Option<bool> {
    match v {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn unquote(v: &str) -> Option<&str> {
    v.strip_prefix('"')?.strip_suffix('"')
}

fn parse_string_array(v: &str) -> Option<Vec<&str>> {
    let inner = v.strip_prefix('[')?.strip_suffix(']')?;
    inner
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(unquote)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mode;

    #[test]
    fn defaults_turn_optional_modules_off() {
        let s = Settings::default();
        assert!(s.widget(Widget::Cpu) && s.widget(Widget::Ping));
        assert!(!s.widget(Widget::GameFps) && !s.widget(Widget::SelfDiag));
        let c = s.config();
        assert!(c.get(SourceId::Cpu).enabled && c.get(SourceId::CpuCores).enabled);
        assert!(!c.get(SourceId::GameFps).enabled && !c.get(SourceId::SelfStat).enabled);
        assert_eq!(c.ping_hosts.len(), 2);
    }

    #[test]
    fn round_trip_keeps_everything() {
        let mut s = Settings {
            theme: ThemePref::Dark,
            view: ViewMode::Graphs,
            show_ips: false,
            compact: true,
            ping_hosts: vec!["9.9.9.9".parse().unwrap(), "::1".parse().unwrap()],
            ..Settings::default()
        };
        s.set_widget(Widget::Disk, false);
        s.set_widget(Widget::SelfDiag, true);
        assert_eq!(Settings::parse(&s.to_toml()), s);
    }

    #[test]
    fn disabling_a_widget_turns_its_sources_off() {
        let mut s = Settings::default();
        s.set_widget(Widget::Cpu, false);
        s.set_widget(Widget::Network, false);
        let c = s.config();
        assert!(!c.get(SourceId::Cpu).enabled && !c.get(SourceId::CpuCores).enabled);
        assert!(!c.get(SourceId::Network).enabled);
        assert_eq!(c.get(SourceId::Network).interval(Mode::Visible), None);
        assert!(c.get(SourceId::Memory).enabled);
    }

    #[test]
    fn disk_and_network_widgets_also_enable_their_slow_sources() {
        let mut s = Settings::default();
        let c = s.config();
        assert!(c.get(SourceId::DiskSpace).enabled && c.get(SourceId::NetInfo).enabled);
        s.set_widget(Widget::Disk, false);
        s.set_widget(Widget::Network, false);
        let c = s.config();
        assert!(!c.get(SourceId::DiskSpace).enabled && !c.get(SourceId::NetInfo).enabled);
    }

    #[test]
    fn view_defaults_to_rings_and_invalid_values_are_ignored() {
        assert_eq!(Settings::default().view, ViewMode::Rings);
        assert!(Settings::default().show_ips);
        let s = Settings::parse("view = \"cubos\"\nshow_ips = no");
        assert_eq!((s.view, s.show_ips), (ViewMode::Rings, true));
        let s = Settings::parse("view = \"graphs\"\nshow_ips = false");
        assert_eq!((s.view, s.show_ips), (ViewMode::Graphs, false));
    }

    #[test]
    fn parser_ignores_garbage_and_comments() {
        let text = "\
# comentario\n\
theme = \"neon\"   # no existe\n\
compact = maybe\n\
future_option = 3\n\
ping_hosts = [\"1.1.1.1\", \"not-an-ip\", \"8.8.4.4\"]  # uno inválido\n\
this line has no equals\n\
[widgets]\n\
cpu = false\n\
unknown_widget = true\n\
[otra_seccion]\n\
cpu = true\n";
        let s = Settings::parse(text);
        assert_eq!(s.theme, ThemePref::System, "valor inválido → por defecto");
        assert!(!s.compact);
        assert_eq!(s.ping_hosts.len(), 2);
        assert!(!s.widget(Widget::Cpu), "solo cuenta la sección [widgets]");
    }

    #[test]
    fn empty_file_gives_defaults_and_empty_hosts_is_allowed() {
        assert_eq!(Settings::parse(""), Settings::default());
        assert!(Settings::parse("ping_hosts = []").ping_hosts.is_empty());
    }

    #[test]
    fn host_list_is_capped() {
        let many: Vec<String> = (1..=20).map(|i| format!("\"10.0.0.{i}\"")).collect();
        let s = Settings::parse(&format!("ping_hosts = [{}]", many.join(",")));
        assert_eq!(s.ping_hosts.len(), MAX_PING_HOSTS);
    }

    #[test]
    fn hash_inside_quotes_is_not_a_comment() {
        assert_eq!(strip_comment("a = \"x#y\" # c"), "a = \"x#y\" ");
    }
}

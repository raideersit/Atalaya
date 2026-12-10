//! Núcleo de Atalaya. No contiene código dependiente del sistema operativo.

mod collector;
mod config;
mod fps;
mod graph;
mod history;
mod ping;
mod rate;
mod ring;
mod scheduler;
mod settings;
mod snapshot;
mod source;

pub use collector::{Collector, State};
pub use config::{Config, Mode, SourceConfig, MIN_INTERVAL};
pub use fps::FrameCounter;
pub use graph::{nice_max, series_max, write_path, VIEW_H, VIEW_W};
pub use history::{History, Series, HISTORY_LEN};
pub use ping::{PingWindow, PING_TIMEOUT, PING_WINDOW};
pub use rate::{cpu_usage, CpuTimes, RateCalc, WindowedRate, MAX_GAP};
pub use ring::RingBuffer;
pub use scheduler::{Scheduler, SourceSet, SLACK};
pub use settings::{Settings, ThemePref, ViewMode, Widget, MAX_PING_HOSTS};
pub use snapshot::{
    Core, Cpu, Disk, DiskSpace, Fan, Fps, Gpu, GpuPower, GpuVendor, Memory, Net, NetInfo, PingHost,
    SelfStat, Snapshot, TempKind, TempSensor, Thermal,
};
pub use source::{Cost, Source, SourceId};

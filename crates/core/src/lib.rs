//! Núcleo de Atalaya. No contiene código dependiente del sistema operativo.

mod collector;
mod config;
mod fps;
mod history;
mod ping;
mod rate;
mod ring;
mod scheduler;
mod snapshot;
mod source;

pub use collector::{Collector, State};
pub use config::{Config, Mode, SourceConfig, MIN_INTERVAL};
pub use fps::FrameCounter;
pub use history::{History, Series, HISTORY_LEN};
pub use ping::{PingWindow, PING_TIMEOUT, PING_WINDOW};
pub use rate::{cpu_usage, CpuTimes, RateCalc, MAX_GAP};
pub use ring::RingBuffer;
pub use scheduler::{Scheduler, SourceSet, SLACK};
pub use snapshot::{
    Core, Cpu, Disk, Fan, Fps, Gpu, GpuPower, GpuVendor, Memory, Net, PingHost, Snapshot, TempKind,
    TempSensor, Thermal,
};
pub use source::{Cost, Source, SourceId};

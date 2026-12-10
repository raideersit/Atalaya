//! Interfaz común de las fuentes de métricas (docs/ARQUITECTURA.md §4.2).

use std::time::Instant;

use crate::Snapshot;

/// Fuentes de métricas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceId {
    /// Uso total de CPU.
    Cpu,
    /// Uso por núcleo y frecuencia.
    CpuCores,
    Memory,
    Disk,
    Network,
    /// Uso, memoria, temperatura, frecuencia y ventilador de cada GPU.
    Gpu,
    /// Temperaturas (CPU, disco, placa) y ventiladores que expone el sistema.
    Thermal,
    /// Latencia, jitter y pérdida hacia los hosts configurados.
    Ping,
    /// Cuadros por segundo que dibuja la propia interfaz de Atalaya.
    AppFps,
    /// FPS de un juego (PresentMon en Windows, MangoHud en Linux). Desactivado por defecto.
    GameFps,
    /// Consumo propio de Atalaya (CPU y RAM): autodiagnóstico.
    SelfStat,
    /// Espacio usado de cada disco o partición (lento: cambia en minutos, no en segundos).
    DiskSpace,
    /// Interfaz de red principal, con su nombre y sus direcciones IP.
    NetInfo,
}

impl SourceId {
    pub const COUNT: usize = 13;
    pub const ALL: [SourceId; Self::COUNT] = [
        SourceId::Cpu,
        SourceId::CpuCores,
        SourceId::Memory,
        SourceId::Disk,
        SourceId::Network,
        SourceId::Gpu,
        SourceId::Thermal,
        SourceId::Ping,
        SourceId::AppFps,
        SourceId::GameFps,
        SourceId::SelfStat,
        SourceId::DiskSpace,
        SourceId::NetInfo,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn name(self) -> &'static str {
        match self {
            SourceId::Cpu => "cpu",
            SourceId::CpuCores => "cpu_cores",
            SourceId::Memory => "memory",
            SourceId::Disk => "disk",
            SourceId::Network => "network",
            SourceId::Gpu => "gpu",
            SourceId::Thermal => "thermal",
            SourceId::Ping => "ping",
            SourceId::AppFps => "app_fps",
            SourceId::GameFps => "game_fps",
            SourceId::SelfStat => "self_stat",
            SourceId::DiskSpace => "disk_space",
            SourceId::NetInfo => "net_info",
        }
    }
}

/// Coste aproximado de una muestra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cost {
    Cheap,
    Medium,
    Expensive,
}

pub trait Source: Send {
    fn id(&self) -> SourceId;

    fn cost(&self) -> Cost {
        Cost::Cheap
    }

    /// Detecta si la fuente existe en este equipo, abre los descriptores o conexiones que va a
    /// reutilizar y dimensiona los campos de `snap` que le tocan. Se llama una vez.
    /// Devuelve `false` si no existe: no se vuelve a consultar y sus campos quedan en N/D.
    fn probe(&mut self, snap: &mut Snapshot) -> bool;

    /// Lee el sistema y escribe solo los campos de esta fuente. No debe asignar memoria ni
    /// lanzar procesos. Las tasas se calculan con el tiempo real transcurrido entre lecturas.
    fn sample(&mut self, now: Instant, out: &mut Snapshot);

    /// La fuente deja de consultarse: quedó desactivada o no tiene intervalo en el modo actual.
    /// Debe liberar lo que sea caro de mantener vivo (por ejemplo, un proceso auxiliar) y poder
    /// reanudarse en el siguiente `sample`. Puede llamarse varias veces seguidas.
    fn idle(&mut self) {}
}

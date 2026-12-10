//! Temperaturas y ventiladores en Windows por LibreHardwareMonitor (LHM).
//!
//! Windows no tiene una API pública para la temperatura de la CPU sin un driver de kernel. Atalaya
//! no instala drivers ni pide administrador: si LHM está corriendo (con sus propios permisos), se
//! leen sus sensores por WMI (`root\LibreHardwareMonitor`) con una conexión que se abre una vez.
//! Sin LHM, la fuente no existe y todo queda en N/D.
//!
//! Límites conocidos:
//! - WMI asigna memoria en cada consulta (no se puede evitar con esta vía).
//! - Si LHM arranca después que Atalaya, no se detecta hasta reiniciar Atalaya.
//! - Las temperaturas de GPU se dejan a la fuente de GPU (D3DKMT/NVML).
//!
//! SIN PROBAR EN HARDWARE TODAVÍA: se verifica en el equipo con Windows 10 y LHM.

use std::time::Instant;

use atalaya_core::{Cost, Fan, Snapshot, Source, SourceId, TempKind, TempSensor};
use serde::Deserialize;
use wmi::WMIConnection;

use crate::win_math::{lhm_cpu_rank, lhm_kind, lhm_label};

const NAMESPACE: &str = "ROOT\\LibreHardwareMonitor";
const FILTER: &str = "SensorType='Temperature' OR SensorType='Fan'";

#[derive(Deserialize)]
#[serde(rename = "Sensor", rename_all = "PascalCase")]
struct SensorInfo {
    identifier: String,
    name: String,
    sensor_type: String,
    parent: String,
}

#[derive(Deserialize)]
#[serde(rename = "Sensor", rename_all = "PascalCase")]
struct SensorValue {
    identifier: String,
    value: Option<f32>,
}

/// Conexión WMI. COM la ata al hilo que la crea: se crea en `probe()`, que corre en el hilo
/// recolector, y solo se usa desde ahí.
struct Conn(WMIConnection);

// SAFETY: `Thermal` se mueve al hilo recolector con `conn = None`. La conexión se crea en
// `probe()` dentro de ese hilo y nunca sale de él: no se comparte ni se usa desde otro hilo.
unsafe impl Send for Conn {}

#[derive(Default)]
pub struct Thermal {
    conn: Option<Conn>,
    /// Identificador LHM de cada posición en `thermal.sensors`.
    temps: Vec<String>,
    fans: Vec<String>,
    cpu: Option<usize>,
}

impl Source for Thermal {
    fn id(&self) -> SourceId {
        SourceId::Thermal
    }

    /// Cada consulta WMI cuesta CPU también en el proceso de LHM.
    fn cost(&self) -> Cost {
        Cost::Expensive
    }

    fn probe(&mut self, snap: &mut Snapshot) -> bool {
        let Ok(conn) = WMIConnection::with_namespace_path(NAMESPACE) else {
            return false;
        };
        let Ok(mut list) = conn.raw_query::<SensorInfo>(format!(
            "SELECT Identifier, Name, SensorType, Parent FROM Sensor WHERE {FILTER}"
        )) else {
            return false;
        };
        list.sort_by(|a, b| a.identifier.cmp(&b.identifier));

        let mut sensors = Vec::new();
        let mut fans = Vec::new();
        let mut best: Option<(u8, usize)> = None;
        for s in list {
            let Some(kind) = lhm_kind(&s.parent) else {
                continue;
            };
            if s.sensor_type == "Fan" {
                fans.push(Fan {
                    label: s.name,
                    rpm: None,
                });
                self.fans.push(s.identifier);
                continue;
            }
            if kind == TempKind::Cpu {
                let cand = (lhm_cpu_rank(&s.name), sensors.len());
                if best.is_none_or(|b| cand.0 < b.0) {
                    best = Some(cand);
                }
            }
            sensors.push(TempSensor {
                label: lhm_label(&s.parent, &s.name, kind),
                kind,
                temp_c: None,
            });
            self.temps.push(s.identifier);
        }
        self.cpu = best.map(|(_, i)| i);
        snap.thermal.sensors = sensors;
        snap.thermal.fans = fans;
        self.conn = Some(Conn(conn));
        !self.temps.is_empty() || !self.fans.is_empty()
    }

    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        out.thermal.sensors.iter_mut().for_each(|t| t.temp_c = None);
        out.thermal.fans.iter_mut().for_each(|f| f.rpm = None);
        out.cpu.temp_c = None;
        let Some(Conn(conn)) = &self.conn else {
            return;
        };
        // Si LHM se cerró, la consulta falla y todo queda en N/D hasta que vuelva.
        let Ok(values) = conn.raw_query::<SensorValue>(format!(
            "SELECT Identifier, Value FROM Sensor WHERE {FILTER}"
        )) else {
            return;
        };
        for v in values {
            if let Some(i) = self.temps.iter().position(|id| *id == v.identifier) {
                out.thermal.sensors[i].temp_c = v.value.filter(|c| (-40.0..=150.0).contains(c));
            } else if let Some(i) = self.fans.iter().position(|id| *id == v.identifier) {
                out.thermal.fans[i].rpm = v.value.filter(|r| *r >= 0.0).map(|r| r as u32);
            }
        }
        out.cpu.temp_c = self.cpu.and_then(|i| out.thermal.sensors[i].temp_c);
    }
}

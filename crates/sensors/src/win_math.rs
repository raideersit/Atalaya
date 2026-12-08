//! Cálculos puros de los adaptadores de Windows (D3DKMT y LibreHardwareMonitor). Viven aparte
//! para probarlos en cualquier sistema.
#![cfg_attr(not(windows), allow(dead_code))]

use atalaya_core::TempKind;

/// Tipo de temperatura según el hardware padre de un sensor de LibreHardwareMonitor
/// (`/intelcpu/0`, `/nvme/1`, `/lpc/nct6798d`…). `None` = GPU: ya la lee la fuente de GPU.
pub fn lhm_kind(parent: &str) -> Option<TempKind> {
    let p = parent.trim_start_matches('/');
    if p.starts_with("gpu") {
        None
    } else if p.starts_with("intelcpu") || p.starts_with("amdcpu") || p.starts_with("cpu") {
        Some(TempKind::Cpu)
    } else if p.starts_with("nvme")
        || p.starts_with("hdd")
        || p.starts_with("ssd")
        || p.starts_with("storage")
    {
        Some(TempKind::Disk)
    } else if p.starts_with("lpc") || p.starts_with("motherboard") || p.starts_with("mainboard") {
        Some(TempKind::Board)
    } else {
        Some(TempKind::Other)
    }
}

/// Prioridad para elegir LA temperatura de CPU entre los sensores de LibreHardwareMonitor
/// (menor es mejor).
pub fn lhm_cpu_rank(name: &str) -> u8 {
    match name {
        "CPU Package" | "Core (Tctl/Tdie)" | "Core (Tdie)" => 0,
        "Core (Tctl)" | "Core Max" => 1,
        _ => 2,
    }
}

/// Uso de la GPU a partir de los tiempos de ejecución por motor (unidades de 100 ns), como hace
/// el Administrador de tareas: el % del motor más ocupado. `None` si no hay lectura previa o si
/// algún contador retrocedió (reinicio del driver).
pub fn engine_usage(prev: &[i64], cur: &[i64], elapsed_100ns: f64) -> Option<f32> {
    if prev.len() != cur.len() || prev.is_empty() || elapsed_100ns <= 0.0 {
        return None;
    }
    let mut max = 0.0f64;
    for (&p, &c) in prev.iter().zip(cur) {
        if c < p {
            return None;
        }
        max = max.max((c - p) as f64 / elapsed_100ns * 100.0);
    }
    Some(max.min(100.0) as f32)
}

/// Convierte la cadena UTF-16 terminada en cero del registro del adaptador.
pub fn wide_to_string(w: &[u16]) -> String {
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end]).trim().to_owned()
}

/// Temperatura de `D3DKMT_ADAPTER_PERFDATA` (décimas de °C). 0 significa "no informado".
pub fn deci_celsius(v: u32) -> Option<f32> {
    let c = v as f32 / 10.0;
    (v != 0 && c <= 150.0).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busiest_engine_wins() {
        // 1 s = 10_000_000 unidades de 100 ns. Motor 3D al 25 %, copia al 60 %.
        let prev = [0, 1_000, 0];
        let cur = [2_500_000, 6_001_000, 0];
        assert_eq!(engine_usage(&prev, &cur, 10_000_000.0), Some(60.0));
    }

    #[test]
    fn counter_reset_is_discarded() {
        assert_eq!(engine_usage(&[100], &[50], 10_000_000.0), None);
        assert_eq!(engine_usage(&[], &[], 10_000_000.0), None);
    }

    #[test]
    fn clamps_to_100() {
        assert_eq!(engine_usage(&[0], &[20_000_000], 10_000_000.0), Some(100.0));
    }

    #[test]
    fn lhm_classification() {
        assert_eq!(lhm_kind("/intelcpu/0"), Some(TempKind::Cpu));
        assert_eq!(lhm_kind("/amdcpu/0"), Some(TempKind::Cpu));
        assert_eq!(lhm_kind("/nvme/0"), Some(TempKind::Disk));
        assert_eq!(lhm_kind("/lpc/nct6798d"), Some(TempKind::Board));
        assert_eq!(lhm_kind("/gpu-nvidia/0"), None);
        assert_eq!(lhm_kind("/battery/0"), Some(TempKind::Other));
        assert!(lhm_cpu_rank("CPU Package") < lhm_cpu_rank("Core Max"));
        assert!(lhm_cpu_rank("Core Max") < lhm_cpu_rank("CPU Core #1"));
    }

    #[test]
    fn wide_strings_and_temps() {
        let mut w = [0u16; 16];
        for (i, c) in "Intel UHD 630".encode_utf16().enumerate() {
            w[i] = c;
        }
        assert_eq!(wide_to_string(&w), "Intel UHD 630");
        assert_eq!(deci_celsius(455), Some(45.5));
        assert_eq!(deci_celsius(0), None);
    }
}

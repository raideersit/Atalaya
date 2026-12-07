//! Frecuencia actual de CPU en Windows.
//!
//! `CallNtPowerInformation(...).CurrentMhz` devuelve la frecuencia nominal (no cambia con el
//! turbo ni con el ahorro de energía), así que no se usa como valor "actual". Lo que sí refleja la
//! frecuencia real es el contador `% Processor Performance`, que se multiplica por la frecuencia
//! base (igual que el Administrador de tareas). Se usa PDH con la consulta abierta una sola vez
//! y un contador por núcleo; ver riesgo R10 en docs/ARQUITECTURA.md.

use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE,
};

type Handle = *mut std::ffi::c_void;

pub struct FreqCounters {
    query: Handle,
    counters: Vec<Option<Handle>>,
}

// SAFETY: los identificadores PDH son enteros opacos y solo se usan desde el hilo recolector.
unsafe impl Send for FreqCounters {}

impl FreqCounters {
    /// `None` si PDH o el contador no existen en este equipo (la frecuencia queda en N/D).
    pub fn open(cores: usize) -> Option<Self> {
        let mut query: Handle = std::ptr::null_mut();
        // SAFETY: puntero de salida válido; fuente de datos nula = contadores en tiempo real.
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != 0 {
            return None;
        }
        let mut me = Self {
            query,
            counters: Vec::with_capacity(cores),
        };
        let mut any = false;
        for i in 0..cores {
            // "grupo,índice": solo el grupo 0 (hasta 64 procesadores lógicos).
            let path: Vec<u16> =
                format!("\\Processor Information(0,{i})\\% Processor Performance\0")
                    .encode_utf16()
                    .collect();
            let mut c: Handle = std::ptr::null_mut();
            // SAFETY: `path` termina en NUL; `c` es un puntero de salida válido.
            let ok =
                i < 64 && unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut c) } == 0;
            any |= ok;
            me.counters.push(ok.then_some(c));
        }
        if !any {
            return None; // Drop cierra la consulta
        }
        // Los contadores de tasa necesitan una lectura previa como referencia.
        // SAFETY: consulta válida.
        unsafe { PdhCollectQueryData(query) };
        Some(me)
    }

    /// Una sola llamada recolecta todos los contadores.
    pub fn collect(&mut self) -> bool {
        // SAFETY: consulta válida.
        unsafe { PdhCollectQueryData(self.query) == 0 }
    }

    /// `% Processor Performance` del núcleo `i` (100 = frecuencia base).
    pub fn performance(&self, i: usize) -> Option<f64> {
        let c = (*self.counters.get(i)?)?;
        let mut v: PDH_FMT_COUNTERVALUE = unsafe { std::mem::zeroed() };
        // SAFETY: contador válido y estructura de salida en la pila.
        let status =
            unsafe { PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut v) };
        // CStatus 0 = PDH_CSTATUS_VALID_DATA; 1 = NEW_DATA también es válido.
        if status != 0 || v.CStatus > 1 {
            return None;
        }
        // SAFETY: se pidió PDH_FMT_DOUBLE y el estado es válido, así que el campo activo es `doubleValue`.
        let pct = unsafe { v.Anonymous.doubleValue };
        (pct > 0.0).then_some(pct)
    }
}

impl Drop for FreqCounters {
    fn drop(&mut self) {
        // SAFETY: consulta abierta por `open` y no cerrada antes.
        unsafe { PdhCloseQuery(self.query) };
    }
}

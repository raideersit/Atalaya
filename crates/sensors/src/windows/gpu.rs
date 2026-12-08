//! GPUs en Windows: NVIDIA por NVML; el resto (Intel, AMD) por D3DKMT, la misma interfaz del
//! kernel gráfico que usa el Administrador de tareas. Sin WMI, sin PDH, sin procesos externos y
//! sin administrador.
//!
//! D3DKMT da: uso por motor (tiempo de ejecución acumulado), memoria dedicada y compartida por
//! segmento, frecuencia del motor 0 y, con drivers WDDM 2.4+, temperatura y ventilador.
//!
//! SIN PROBAR EN HARDWARE TODAVÍA: se verifica en el equipo con Windows 10 (NVIDIA + Intel UHD).

use std::mem::{size_of, zeroed};
use std::time::Instant;

use atalaya_core::{Cost, Gpu, GpuPower, GpuVendor, Snapshot, Source, SourceId};
use windows_sys::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, D3DKMTQueryStatistics,
    D3DKMT_ADAPTERINFO, D3DKMT_ADAPTERREGISTRYINFO, D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER,
    D3DKMT_ENUMADAPTERS2, D3DKMT_QUERYADAPTERINFO, D3DKMT_QUERYSTATISTICS,
    D3DKMT_QUERYSTATISTICS_ADAPTER, D3DKMT_QUERYSTATISTICS_NODE, D3DKMT_QUERYSTATISTICS_SEGMENT,
    D3DKMT_QUERY_DEVICE_IDS, KMTQAITYPE_ADAPTERPERFDATA, KMTQAITYPE_ADAPTERREGISTRYINFO,
    KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, KMTQUERYADAPTERINFOTYPE,
};
use windows_sys::Win32::Foundation::LUID;

use crate::nvml::Nvidia;
use crate::win_math::{deci_celsius, engine_usage, wide_to_string};

const VENDOR_NVIDIA: u32 = 0x10de;
const VENDOR_AMD: u32 = 0x1002;
const VENDOR_INTEL: u32 = 0x8086;
/// "Microsoft Basic Render Driver" (WARP): renderizado por software, no es una GPU.
const VENDOR_MICROSOFT: u32 = 0x1414;

#[derive(Default)]
pub struct Gpus {
    nvidia: Option<Nvidia>,
    devs: Vec<Dev>,
}

enum Dev {
    Nvml(u32),
    Kmt(Adapter),
}

struct Adapter {
    handle: u32,
    luid: LUID,
    nodes: u32,
    segments: u32,
    prev: Vec<i64>,
    cur: Vec<i64>,
    prev_t: Option<Instant>,
}

impl Drop for Adapter {
    fn drop(&mut self) {
        close(self.handle);
    }
}

fn close(handle: u32) {
    let c = D3DKMT_CLOSEADAPTER { hAdapter: handle };
    // SAFETY: cierra un handle obtenido de D3DKMTEnumAdapters2.
    unsafe { D3DKMTCloseAdapter(&c) };
}

/// `D3DKMTQueryAdapterInfo` con una estructura de salida del tipo pedido.
fn query_info<T>(handle: u32, kind: KMTQUERYADAPTERINFOTYPE, data: &mut T) -> bool {
    let mut q = D3DKMT_QUERYADAPTERINFO {
        hAdapter: handle,
        Type: kind,
        pPrivateDriverData: data as *mut T as *mut _,
        PrivateDriverDataSize: size_of::<T>() as u32,
    };
    // SAFETY: `data` es válido y del tamaño declarado durante la llamada.
    unsafe { D3DKMTQueryAdapterInfo(&mut q) >= 0 }
}

/// `D3DKMTQueryStatistics` de un tipo y, si aplica, un índice de nodo o segmento.
fn query_stats(luid: LUID, kind: i32, id: u32) -> Option<D3DKMT_QUERYSTATISTICS> {
    // SAFETY: estructura POD; cero es un valor inicial válido.
    let mut q: D3DKMT_QUERYSTATISTICS = unsafe { zeroed() };
    q.Type = kind;
    q.AdapterLuid = luid;
    // El campo de la unión que se usa depende del tipo; nodo y segmento comparten diseño (u32).
    q.Anonymous.QueryNode.NodeId = id;
    // SAFETY: `q` es una consulta válida y vive durante la llamada.
    (unsafe { D3DKMTQueryStatistics(&q) } >= 0).then_some(q)
}

impl Adapter {
    /// Totales de memoria: los segmentos con `Aperture` son memoria del sistema (compartida).
    fn memory(&self, g: &mut Gpu, totals: bool) {
        let (mut ded, mut sh, mut ded_lim, mut sh_lim) = (0u64, 0u64, 0u64, 0u64);
        let mut ok = false;
        for s in 0..self.segments {
            let Some(q) = query_stats(self.luid, D3DKMT_QUERYSTATISTICS_SEGMENT, s) else {
                continue;
            };
            // SAFETY: para el tipo SEGMENT el resultado válido es SegmentInformation.
            let info = unsafe { q.QueryResult.SegmentInformation };
            ok = true;
            if info.Aperture != 0 {
                sh += info.BytesResident;
                sh_lim += info.CommitLimit;
            } else {
                ded += info.BytesResident;
                ded_lim += info.CommitLimit;
            }
        }
        if !ok {
            g.vram_used = None;
            g.shared_used = None;
            return;
        }
        // Una GPU integrada no tiene segmentos dedicados reales: VRAM queda en N/D.
        g.vram_used = (ded_lim > 0).then_some(ded);
        g.shared_used = (sh_lim > 0).then_some(sh);
        if totals {
            g.vram_total = (ded_lim > 0).then_some(ded_lim);
            g.shared_total = (sh_lim > 0).then_some(sh_lim);
        }
    }

    fn sample(&mut self, now: Instant, g: &mut Gpu) {
        let mut all = true;
        let mut freq_hz = 0u64;
        for n in 0..self.nodes {
            match query_stats(self.luid, D3DKMT_QUERYSTATISTICS_NODE, n) {
                Some(q) => {
                    // SAFETY: para el tipo NODE el resultado válido es NodeInformation.
                    let info = unsafe { q.QueryResult.NodeInformation };
                    self.cur[n as usize] = info.GlobalInformation.RunningTime;
                    if n == 0 {
                        freq_hz = info.NodePerfData.Frequency;
                    }
                }
                None => all = false,
            }
        }
        g.usage = match (all, self.prev_t) {
            (true, Some(t)) => engine_usage(
                &self.prev,
                &self.cur,
                now.duration_since(t).as_secs_f64() * 1e7,
            ),
            _ => None,
        };
        if all {
            std::mem::swap(&mut self.prev, &mut self.cur);
            self.prev_t = Some(now);
        } else {
            self.prev_t = None;
        }
        g.freq_mhz = (freq_hz > 0).then_some((freq_hz / 1_000_000) as u32);

        self.memory(g, false);

        // SAFETY: estructura POD; cero es un valor inicial válido.
        let mut perf: D3DKMT_ADAPTER_PERFDATA = unsafe { zeroed() };
        if query_info(self.handle, KMTQAITYPE_ADAPTERPERFDATA, &mut perf) {
            g.temp_c = deci_celsius(perf.Temperature);
            // 0 RPM es ambiguo aquí (ventilador parado o dato no informado): se toma como N/D.
            g.fan_rpm = (perf.FanRPM > 0).then_some(perf.FanRPM);
        } else {
            g.temp_c = None;
            g.fan_rpm = None;
        }
    }
}

impl Source for Gpus {
    fn id(&self) -> SourceId {
        SourceId::Gpu
    }

    fn cost(&self) -> Cost {
        Cost::Medium
    }

    fn probe(&mut self, snap: &mut Snapshot) -> bool {
        let mut gpus = Vec::new();

        self.nvidia = Nvidia::init();
        if let Some(nv) = &self.nvidia {
            for i in 0..nv.count() {
                let mut g = Gpu::default();
                nv.identify(i, &mut g);
                gpus.push(g);
                self.devs.push(Dev::Nvml(i));
            }
        }
        let have_nvml = !self.devs.is_empty();

        // Primera llamada: cuántos adaptadores hay. Segunda: abrirlos.
        // SAFETY: estructura POD; con pAdapters nulo la API solo informa NumAdapters.
        let mut e: D3DKMT_ENUMADAPTERS2 = unsafe { zeroed() };
        if unsafe { D3DKMTEnumAdapters2(&mut e) } >= 0 && e.NumAdapters > 0 {
            // SAFETY: estructura POD.
            let mut list: Vec<D3DKMT_ADAPTERINFO> =
                vec![unsafe { zeroed() }; e.NumAdapters as usize];
            e.pAdapters = list.as_mut_ptr();
            // SAFETY: `list` tiene capacidad para NumAdapters entradas.
            if unsafe { D3DKMTEnumAdapters2(&mut e) } >= 0 {
                list.truncate(e.NumAdapters as usize);
                for a in list {
                    let mut ids: D3DKMT_QUERY_DEVICE_IDS = unsafe { zeroed() };
                    let vendor =
                        if query_info(a.hAdapter, KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, &mut ids) {
                            ids.DeviceIds.VendorID
                        } else {
                            0
                        };
                    // WARP no es una GPU; las NVIDIA ya las cubre NVML con más detalle.
                    if vendor == VENDOR_MICROSOFT || (vendor == VENDOR_NVIDIA && have_nvml) {
                        close(a.hAdapter);
                        continue;
                    }
                    let Some(info) = query_stats(a.AdapterLuid, D3DKMT_QUERYSTATISTICS_ADAPTER, 0)
                    else {
                        close(a.hAdapter);
                        continue;
                    };
                    // SAFETY: para el tipo ADAPTER el resultado válido es AdapterInformation.
                    let ai = unsafe { info.QueryResult.AdapterInformation };
                    let mut reg: D3DKMT_ADAPTERREGISTRYINFO = unsafe { zeroed() };
                    let name = if query_info(a.hAdapter, KMTQAITYPE_ADAPTERREGISTRYINFO, &mut reg) {
                        wide_to_string(&reg.AdapterString)
                    } else {
                        String::new()
                    };
                    let mut g = Gpu {
                        name: if name.is_empty() {
                            format!("GPU {vendor:04x}")
                        } else {
                            name
                        },
                        vendor: match vendor {
                            VENDOR_AMD => GpuVendor::Amd,
                            VENDOR_INTEL => GpuVendor::Intel,
                            VENDOR_NVIDIA => GpuVendor::Nvidia,
                            _ => GpuVendor::Other,
                        },
                        ..Default::default()
                    };
                    let adapter = Adapter {
                        handle: a.hAdapter,
                        luid: a.AdapterLuid,
                        nodes: ai.NodeCount,
                        segments: ai.NbSegments,
                        prev: vec![0; ai.NodeCount as usize],
                        cur: vec![0; ai.NodeCount as usize],
                        prev_t: None,
                    };
                    adapter.memory(&mut g, true);
                    g.clear_readings();
                    gpus.push(g);
                    self.devs.push(Dev::Kmt(adapter));
                }
            }
        }
        snap.gpus = gpus;
        !self.devs.is_empty()
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        for (d, g) in self.devs.iter_mut().zip(&mut out.gpus) {
            match d {
                Dev::Nvml(i) => match &self.nvidia {
                    Some(nv) => nv.read(*i, g),
                    None => g.clear_readings(),
                },
                Dev::Kmt(a) => a.sample(now, g),
            }
            // Windows no expone aquí el estado de energía de forma fiable (pendiente, riesgo R15).
            g.power = GpuPower::Unknown;
        }
    }
}

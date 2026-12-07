use std::time::Instant;

use atalaya_core::{Snapshot, Source, SourceId};
use windows_sys::Wdk::System::SystemInformation::NtQuerySystemInformation;
use windows_sys::Win32::System::SystemInformation::{
    GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
};

const SYSTEM_PAGEFILE_INFORMATION: i32 = 18;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;

/// Cabecera de cada entrada de `SYSTEM_PAGEFILE_INFORMATION` (el nombre que sigue no se usa).
#[repr(C)]
struct PageFileEntry {
    next_entry_offset: u32,
    total_size: u32, // en páginas
    total_in_use: u32,
    _peak_usage: u32,
}

#[derive(Default)]
pub struct Memory {
    page_size: u64,
    pagefile_buf: Vec<u8>,
}

impl Memory {
    /// Suma tamaño y uso de todos los archivos de paginación, en bytes.
    fn swap(&mut self) -> Option<(u64, u64)> {
        for _ in 0..3 {
            let mut returned = 0u32;
            // SAFETY: el búfer es válido para `len` bytes durante la llamada.
            let status = unsafe {
                NtQuerySystemInformation(
                    SYSTEM_PAGEFILE_INFORMATION,
                    self.pagefile_buf.as_mut_ptr().cast(),
                    self.pagefile_buf.len() as u32,
                    &mut returned,
                )
            };
            if status == STATUS_INFO_LENGTH_MISMATCH {
                // Solo ocurre si aparecen más archivos de paginación: se crece una vez y se reutiliza.
                self.pagefile_buf.resize(returned as usize + 512, 0);
                continue;
            }
            if status < 0 {
                return None;
            }
            let (mut total, mut used) = (0u64, 0u64);
            let mut off = 0usize;
            while off + std::mem::size_of::<PageFileEntry>() <= self.pagefile_buf.len()
                && returned > 0
            {
                // SAFETY: se comprobó que la cabecera cabe dentro del búfer; `read_unaligned`
                // evita suponer alineación.
                let e = unsafe {
                    std::ptr::read_unaligned(
                        self.pagefile_buf.as_ptr().add(off).cast::<PageFileEntry>(),
                    )
                };
                total += u64::from(e.total_size) * self.page_size;
                used += u64::from(e.total_in_use) * self.page_size;
                if e.next_entry_offset == 0 {
                    break;
                }
                off += e.next_entry_offset as usize;
            }
            return Some((total, used));
        }
        None
    }
}

impl Source for Memory {
    fn id(&self) -> SourceId {
        SourceId::Memory
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        let mut si: SYSTEM_INFO = unsafe { std::mem::zeroed() };
        // SAFETY: estructura válida en la pila.
        unsafe { GetSystemInfo(&mut si) };
        self.page_size = u64::from(si.dwPageSize.max(4096));
        self.pagefile_buf = vec![0; 1024];
        read_status().is_some()
    }

    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        let m = &mut out.memory;
        match read_status() {
            Some(s) => {
                m.total = Some(s.ullTotalPhys);
                m.available = Some(s.ullAvailPhys);
                m.used = Some(s.ullTotalPhys.saturating_sub(s.ullAvailPhys));
            }
            None => {
                m.total = None;
                m.available = None;
                m.used = None;
            }
        }
        let swap = self.swap();
        m.swap_total = swap.map(|s| s.0);
        m.swap_used = swap.map(|s| s.1);
    }
}

fn read_status() -> Option<MEMORYSTATUSEX> {
    let mut s: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    s.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: `dwLength` está inicializado como exige la API.
    (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some(s)
}

use std::time::Instant;

use atalaya_core::{RateCalc, Snapshot, Source, SourceId};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE};
use windows_sys::Win32::System::IO::DeviceIoControl;

/// Máximo de discos físicos que se revisan al detectar.
const MAX_DRIVES: u32 = 32;

#[derive(Default)]
pub struct Disk {
    handles: Vec<HANDLE>,
    read: RateCalc,
    write: RateCalc,
}

// SAFETY: un HANDLE es un entero opaco del kernel; se usa solo desde el hilo recolector.
unsafe impl Send for Disk {}

impl Drop for Disk {
    fn drop(&mut self) {
        for &h in &self.handles {
            // SAFETY: handles abiertos por esta estructura y no cerrados antes.
            unsafe { CloseHandle(h) };
        }
    }
}

fn perf(h: HANDLE) -> Option<DISK_PERFORMANCE> {
    let mut p = DISK_PERFORMANCE::default();
    let mut returned = 0u32;
    // SAFETY: búfer de salida del tamaño de DISK_PERFORMANCE; sin búfer de entrada.
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_DISK_PERFORMANCE,
            std::ptr::null(),
            0,
            (&mut p as *mut DISK_PERFORMANCE).cast(),
            std::mem::size_of::<DISK_PERFORMANCE>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(p)
}

impl Source for Disk {
    fn id(&self) -> SourceId {
        SourceId::Disk
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        for n in 0..MAX_DRIVES {
            let path: Vec<u16> = format!("\\\\.\\PhysicalDrive{n}\0")
                .encode_utf16()
                .collect();
            // Acceso 0: basta para consultar contadores y no requiere administrador.
            // SAFETY: `path` termina en NUL y vive durante la llamada.
            let h = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            let _ = GENERIC_READ;
            if h == INVALID_HANDLE_VALUE {
                continue;
            }
            if perf(h).is_some() {
                self.handles.push(h);
            } else {
                // SAFETY: handle recién abierto.
                unsafe { CloseHandle(h) };
            }
        }
        !self.handles.is_empty()
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        let (mut r, mut w, mut ok) = (0u64, 0u64, 0usize);
        for &h in &self.handles {
            if let Some(p) = perf(h) {
                r += p.BytesRead.max(0) as u64;
                w += p.BytesWritten.max(0) as u64;
                ok += 1;
            }
        }
        if ok == 0 {
            out.disk = Default::default();
            return;
        }
        // Si un disco extraíble desaparece, el total retrocede y RateCalc descarta esa muestra.
        out.disk.read_bps = self.read.update(now, r);
        out.disk.write_bps = self.write.update(now, w);
    }
}

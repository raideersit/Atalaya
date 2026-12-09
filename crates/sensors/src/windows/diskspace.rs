//! Espacio usado de los discos en Windows: unidades fijas (C:, D:…) con `GetDiskFreeSpaceExW`.
//! Las unidades de red, de CD y extraíbles no cuentan. Sin administrador.
//!
//! SIN PROBAR EN HARDWARE TODAVÍA: se verifica en el equipo con Windows.

use std::time::Instant;

use atalaya_core::{DiskSpace, Snapshot, Source, SourceId};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
};

const DRIVE_FIXED: u32 = 3;
const MAX_DISKS: usize = 8;

#[derive(Default)]
pub struct DiskSpaceSource;

impl Source for DiskSpaceSource {
    fn id(&self) -> SourceId {
        SourceId::DiskSpace
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        true
    }

    /// Cada 10 s se vuelve a listar: los discos pueden aparecer y desaparecer.
    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        out.disk_space.clear();
        // SAFETY: llamadas sin estado; las rutas son cadenas UTF-16 terminadas en cero.
        let mask = unsafe { GetLogicalDrives() };
        for i in 0..26u32 {
            if mask & (1 << i) == 0 || out.disk_space.len() == MAX_DISKS {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root: Vec<u16> = format!("{letter}:\\")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            // SAFETY: `root` termina en cero y vive durante las llamadas.
            unsafe {
                if GetDriveTypeW(root.as_ptr()) != DRIVE_FIXED {
                    continue;
                }
                let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
                if GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) == 0
                    || total == 0
                {
                    continue;
                }
                out.disk_space.push(DiskSpace {
                    name: format!("{letter}:"),
                    used: total.saturating_sub(free),
                    total,
                });
            }
        }
    }
}

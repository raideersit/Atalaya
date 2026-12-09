//! Espacio usado de los discos en Linux: lee los puntos de montaje de `/proc/self/mountinfo` y
//! pregunta el espacio con `statvfs` (una llamada al kernel por disco, sin procesos externos).
//!
//! Solo cuentan los sistemas de archivos reales (ext4, btrfs, xfs, vfat, ntfs…); `tmpfs`, `proc`,
//! `sysfs`, contenedores y similares se ignoran. Varios montajes del mismo dispositivo (por
//! ejemplo los subvolúmenes de btrfs: `/` y `/home`) cuentan una sola vez, con el primero.

use std::ffi::CString;
use std::time::Instant;

use atalaya_core::{DiskSpace, Snapshot, Source, SourceId};

use super::sources::ProcFile;

/// Discos mostrados como máximo (la tarjeta no puede crecer sin límite con muchos montajes).
const MAX_DISKS: usize = 8;

const REAL_FS: [&str; 13] = [
    "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "vfat", "exfat", "ntfs", "ntfs3", "fuseblk",
    "zfs", "bcachefs",
];

#[derive(Debug, PartialEq, Eq)]
pub struct Mount {
    pub dev: String,
    pub path: String,
    pub fstype: String,
}

/// En `mountinfo` los espacios y otros caracteres van como `\040` (octal).
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1..i + 4].iter().all(u8::is_ascii_digit) {
            let v = (b[i + 1] - b'0') as u32 * 64
                + (b[i + 2] - b'0') as u32 * 8
                + (b[i + 3] - b'0') as u32;
            if v < 256 {
                out.push(v as u8);
                i += 4;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Montajes de sistemas de archivos reales, sin repetir dispositivo. Una última línea cortada (el
/// búfer es acotado) se ignora.
pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    let complete = &text[..text.rfind('\n').map_or(0, |i| i + 1)];
    let mut out: Vec<Mount> = Vec::new();
    for line in complete.lines() {
        let Some((left, right)) = line.split_once(" - ") else {
            continue;
        };
        let fstype = right.split_ascii_whitespace().next().unwrap_or("");
        if !REAL_FS.contains(&fstype) {
            continue;
        }
        let mut f = left.split_ascii_whitespace();
        let (dev, path) = (f.nth(2), f.nth(1)); // campos 3 (major:minor) y 5 (punto de montaje)
        let (Some(dev), Some(path)) = (dev, path) else {
            continue;
        };
        if out.iter().any(|m| m.dev == dev) {
            continue;
        }
        out.push(Mount {
            dev: dev.to_owned(),
            path: unescape(path),
            fstype: fstype.to_owned(),
        });
        if out.len() == MAX_DISKS {
            break;
        }
    }
    out
}

/// `(usado, total)` en bytes, como lo calcula `df`: el total es lo usado más lo disponible para un
/// usuario normal (descuenta el espacio reservado del sistema de archivos).
fn statvfs(path: &str) -> Option<(u64, u64)> {
    let c = CString::new(path).ok()?;
    // SAFETY: estructura POD que `statvfs` rellena; `c` vive durante la llamada.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let frsize = s.f_frsize as u64;
    let used = (s.f_blocks as u64).saturating_sub(s.f_bfree as u64) * frsize;
    let total = used + s.f_bavail as u64 * frsize;
    (total > 0).then_some((used, total))
}

#[derive(Default)]
pub(super) struct DiskSpaceSource {
    file: Option<ProcFile>,
}

impl Source for DiskSpaceSource {
    fn id(&self) -> SourceId {
        SourceId::DiskSpace
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        self.file = ProcFile::open("/proc/self/mountinfo", 64 * 1024);
        self.file.is_some()
    }

    /// Los discos pueden aparecer y desaparecer (un USB): se reconstruye la lista en cada muestra
    /// (cada 10 s; no es el camino caliente).
    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        let mounts = self
            .file
            .as_mut()
            .and_then(|f| f.read())
            .map(parse_mountinfo)
            .unwrap_or_default();
        out.disk_space = mounts
            .into_iter()
            .filter_map(|m| {
                let (used, total) = statvfs(&m.path)?;
                Some(DiskSpace {
                    name: m.path,
                    used,
                    total,
                })
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
46 1 0:38 /root / rw,relatime shared:1 - btrfs /dev/nvme0n1p3 rw,subvol=/root\n\
41 46 0:9 / /dev rw,nosuid shared:2 - devtmpfs devtmpfs rw\n\
44 41 0:29 / /dev/shm rw,nosuid shared:3 - tmpfs tmpfs rw\n\
60 46 0:38 /home /home rw,relatime shared:30 - btrfs /dev/nvme0n1p3 rw,subvol=/home\n\
70 46 259:1 / /boot/efi rw,relatime shared:40 - vfat /dev/nvme0n1p1 rw\n\
71 46 8:17 / /mnt/Mi\\040disco rw,relatime shared:41 - ntfs3 /dev/sdb1 rw\n\
72 46 0:50 / /sys rw - sysfs sysfs rw\n";

    #[test]
    fn keeps_real_filesystems_once_per_device() {
        let m = parse_mountinfo(SAMPLE);
        let paths: Vec<&str> = m.iter().map(|x| x.path.as_str()).collect();
        // /home es otro subvolumen del mismo dispositivo que /: no se repite.
        assert_eq!(paths, ["/", "/boot/efi", "/mnt/Mi disco"]);
        assert_eq!(m[1].fstype, "vfat");
    }

    #[test]
    fn partial_last_line_and_garbage_are_ignored() {
        let cut = format!("{SAMPLE}73 46 8:33 / /mnt/cortado rw - ext4 /dev/sdc1");
        assert_eq!(parse_mountinfo(&cut).len(), 3);
        assert!(parse_mountinfo("no es mountinfo\n- ext4\n").is_empty());
        assert!(parse_mountinfo("").is_empty());
    }

    #[test]
    fn octal_escapes() {
        assert_eq!(unescape("/mnt/a\\040b"), "/mnt/a b");
        assert_eq!(unescape("/mnt/ok"), "/mnt/ok");
        assert_eq!(unescape("\\04"), "\\04", "escape incompleto: se deja igual");
    }

    #[test]
    fn disk_count_is_capped() {
        let many: String = (0..20)
            .map(|i| format!("{i} 1 8:{i} / /mnt/d{i} rw - ext4 /dev/sd{i} rw\n"))
            .collect();
        assert_eq!(parse_mountinfo(&many).len(), MAX_DISKS);
    }

    #[test]
    fn reads_this_machine_with_sane_numbers() {
        let mut s = DiskSpaceSource::default();
        let mut snap = Snapshot::default();
        assert!(s.probe(&mut snap));
        s.sample(Instant::now(), &mut snap);
        // En un entorno sin discos reales (un contenedor) la lista puede estar vacía.
        for d in &snap.disk_space {
            assert!(d.total > 0 && d.used <= d.total, "{d:?}");
            assert!(!d.name.is_empty());
        }
    }
}

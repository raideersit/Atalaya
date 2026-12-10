//! Interfaz de red principal en Linux: nombre y direcciones IPv4 e IPv6, con `getifaddrs` (una
//! llamada al kernel, sin procesos externos).
//!
//! "Principal" es la primera interfaz física (Ethernet, Wi-Fi, USB: tiene `device` en sysfs) que
//! está activa y tiene IPv4; si ninguna tiene, la primera física con cualquier dirección. Los
//! virtuales (`lo`, `docker0`, `veth…`, VPN) no cuentan.

use std::ffi::CStr;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::time::Instant;

use atalaya_core::{Snapshot, Source, SourceId};

use crate::netpick::{pick, Candidate};

fn candidates() -> Option<Vec<Candidate>> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs rellena una lista que se libera con freeifaddrs.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return None;
    }
    let mut out: Vec<Candidate> = Vec::new();
    let mut cur = list;
    // SAFETY: se recorre la lista enlazada que acaba de devolver el sistema, sin modificarla.
    unsafe {
        while !cur.is_null() {
            let a = &*cur;
            cur = a.ifa_next;
            let up = a.ifa_flags & (libc::IFF_UP as u32) != 0
                && a.ifa_flags & (libc::IFF_RUNNING as u32) != 0
                && a.ifa_flags & (libc::IFF_LOOPBACK as u32) == 0;
            if !up || a.ifa_addr.is_null() {
                continue;
            }
            let name = CStr::from_ptr(a.ifa_name).to_string_lossy().into_owned();
            let i = match out.iter().position(|c| c.name == name) {
                Some(i) => i,
                None => {
                    let physical = Path::new("/sys/class/net")
                        .join(&name)
                        .join("device")
                        .exists();
                    out.push(Candidate {
                        name,
                        physical,
                        ..Default::default()
                    });
                    out.len() - 1
                }
            };
            match (*a.ifa_addr).sa_family as libc::c_int {
                libc::AF_INET => {
                    let s = &*(a.ifa_addr as *const libc::sockaddr_in);
                    out[i]
                        .ipv4
                        .get_or_insert(Ipv4Addr::from(s.sin_addr.s_addr.to_ne_bytes()));
                }
                libc::AF_INET6 => {
                    let s = &*(a.ifa_addr as *const libc::sockaddr_in6);
                    out[i].ipv6.push(Ipv6Addr::from(s.sin6_addr.s6_addr));
                }
                _ => {}
            }
        }
        libc::freeifaddrs(list);
    }
    Some(out)
}

#[derive(Default)]
pub(super) struct NetInfoSource;

impl Source for NetInfoSource {
    fn id(&self) -> SourceId {
        SourceId::NetInfo
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        candidates().is_some()
    }

    /// Cada 10 s: las direcciones cambian al conectarse a otra red, no cada segundo.
    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        out.net_info = candidates().map(pick).unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn getifaddrs_works_on_this_machine() {
        // Siempre hay al menos `lo`; el resultado final puede ser N/D si no hay interfaz física.
        assert!(candidates().is_some());
    }
}

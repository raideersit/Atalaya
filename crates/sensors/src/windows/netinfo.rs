//! Interfaz de red principal en Windows: nombre y direcciones IP con `GetAdaptersAddresses`.
//! Solo Ethernet y Wi-Fi con el enlace activo (los adaptadores virtuales, VPN y loopback no
//! cuentan). Sin administrador.
//!
//! SIN PROBAR EN HARDWARE TODAVÍA: se verifica en el equipo con Windows.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Instant;

use atalaya_core::{Snapshot, Source, SourceId};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_IN, SOCKADDR_IN6};

use crate::netpick::{pick, Candidate};

const IF_TYPE_ETHERNET: u32 = 6;
const IF_TYPE_IEEE80211: u32 = 71;
const ERROR_BUFFER_OVERFLOW: u32 = 111;

fn wide_to_string(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: cadena UTF-16 terminada en cero que entrega el sistema.
    unsafe {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

fn candidates() -> Option<Vec<Candidate>> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    // El tamaño que hace falta cambia entre llamadas: se pide, se reserva y se reintenta.
    let mut size = 16 * 1024u32;
    let mut buf: Vec<u64> = vec![0; size as usize / 8 + 1];
    for _ in 0..3 {
        // SAFETY: `buf` tiene `size` bytes, alineados a 8, para que el sistema escriba la lista.
        let r = unsafe {
            GetAdaptersAddresses(
                0, // AF_UNSPEC: IPv4 e IPv6
                flags,
                std::ptr::null(),
                buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut size,
            )
        };
        if r == ERROR_BUFFER_OVERFLOW {
            buf = vec![0; size as usize / 8 + 1];
            continue;
        }
        if r != 0 {
            return None;
        }
        let mut out = Vec::new();
        let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        // SAFETY: se recorre la lista enlazada que acaba de escribir el sistema en `buf`.
        unsafe {
            while !cur.is_null() {
                let a = &*cur;
                cur = a.Next;
                if a.OperStatus != IfOperStatusUp
                    || !(a.IfType == IF_TYPE_ETHERNET || a.IfType == IF_TYPE_IEEE80211)
                {
                    continue;
                }
                let mut c = Candidate {
                    name: wide_to_string(a.FriendlyName),
                    physical: true,
                    ..Default::default()
                };
                let mut u = a.FirstUnicastAddress;
                while !u.is_null() {
                    let sa = (*u).Address.lpSockaddr;
                    if !sa.is_null() {
                        match (*sa).sa_family {
                            AF_INET => {
                                let s = &*(sa as *const SOCKADDR_IN);
                                c.ipv4.get_or_insert(Ipv4Addr::from(
                                    s.sin_addr.S_un.S_addr.to_ne_bytes(),
                                ));
                            }
                            AF_INET6 => {
                                let s = &*(sa as *const SOCKADDR_IN6);
                                c.ipv6.push(Ipv6Addr::from(s.sin6_addr.u.Byte));
                            }
                            _ => {}
                        }
                    }
                    u = (*u).Next;
                }
                out.push(c);
            }
        }
        return Some(out);
    }
    None
}

#[derive(Default)]
pub struct NetInfoSource;

impl Source for NetInfoSource {
    fn id(&self) -> SourceId {
        SourceId::NetInfo
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        true
    }

    fn sample(&mut self, _: Instant, out: &mut Snapshot) {
        out.net_info = candidates().map(pick).unwrap_or_default();
    }
}

//! Ping en Windows con `IcmpSendEcho2` (iphlpapi), sin administrador y sin lanzar `ping.exe`.
//!
//! Cada envío es asíncrono con un evento: el sistema mide el tiempo de ida y vuelta y deja la
//! respuesta en un búfer. La muestra siguiente comprueba el evento sin esperar
//! (`WaitForSingleObject(…, 0)`), así que el hilo recolector no se despierta por cada paquete.
//!
//! Resolución: Windows da el tiempo en milisegundos enteros (0 ms en una red local muy rápida).
//!
//! SIN PROBAR EN HARDWARE TODAVÍA: se verifica en el equipo con Windows 10.

use std::net::IpAddr;
use std::time::Instant;

use atalaya_core::{PingHost, PingWindow, Snapshot, Source, SourceId, MAX_GAP, PING_TIMEOUT};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    Icmp6CreateFile, Icmp6ParseReplies, Icmp6SendEcho2, IcmpCloseHandle, IcmpCreateFile,
    IcmpParseReplies, IcmpSendEcho2, ICMPV6_ECHO_REPLY_LH, ICMP_ECHO_REPLY, IP_SUCCESS,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET6, SOCKADDR_IN6};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};

use crate::icmp;

/// Búfer de respuesta: cabe de sobra `ICMP_ECHO_REPLY` + datos + 8 + `IO_STATUS_BLOCK`, como
/// exige la API en modo asíncrono. En `u64` para que quede alineado a 8 bytes.
const REPLY_WORDS: usize = 32;
const REPLY_BYTES: u32 = (REPLY_WORDS * 8) as u32;

struct Host {
    addr: IpAddr,
    event: HANDLE,
    /// El sistema escribe aquí de forma asíncrona: no se mueve (está en el montón) ni se reutiliza
    /// mientras haya un envío pendiente.
    reply: Box<[u64; REPLY_WORDS]>,
    pending: Option<Instant>,
    /// El resultado pendiente no debe contarse (el equipo estuvo suspendido).
    discard: bool,
    window: PingWindow,
}

pub struct Ping {
    hosts: Vec<Host>,
    v4: HANDLE,
    v6: HANDLE,
    seq: u16,
    last: Option<Instant>,
}

// SAFETY: los HANDLE de ICMP y de eventos son del proceso, no del hilo. `Ping` solo se usa desde
// un hilo a la vez (el recolector) y nunca se comparte.
unsafe impl Send for Ping {}

fn valid(h: HANDLE) -> bool {
    !h.is_null() && h != INVALID_HANDLE_VALUE
}

impl Ping {
    pub fn new(hosts: &[IpAddr]) -> Self {
        Self {
            hosts: hosts
                .iter()
                .map(|&addr| Host {
                    addr,
                    event: std::ptr::null_mut(),
                    reply: Box::new([0; REPLY_WORDS]),
                    pending: None,
                    discard: false,
                    window: PingWindow::default(),
                })
                .collect(),
            v4: INVALID_HANDLE_VALUE,
            v6: INVALID_HANDLE_VALUE,
            seq: 0,
            last: None,
        }
    }

    fn handle_for(&self, addr: IpAddr) -> HANDLE {
        match addr {
            IpAddr::V4(_) => self.v4,
            IpAddr::V6(_) => self.v6,
        }
    }
}

/// Recoge el resultado si ya llegó. Devuelve `true` si el envío terminó (con o sin respuesta).
fn collect(h: &mut Host) -> bool {
    // SAFETY: evento válido creado en probe(); espera de 0 ms, no bloquea.
    if unsafe { WaitForSingleObject(h.event, 0) } != WAIT_OBJECT_0 {
        return false;
    }
    let buf = h.reply.as_mut_ptr() as *mut core::ffi::c_void;
    // SAFETY: el evento está señalado, así que el sistema terminó de escribir el búfer.
    let result = unsafe {
        match h.addr {
            IpAddr::V4(_) => {
                if IcmpParseReplies(buf, REPLY_BYTES) > 0 {
                    let r = std::ptr::read_unaligned(buf as *const ICMP_ECHO_REPLY);
                    Some((r.Status, r.RoundTripTime))
                } else {
                    None
                }
            }
            IpAddr::V6(_) => {
                if Icmp6ParseReplies(buf, REPLY_BYTES) > 0 {
                    let r = std::ptr::read_unaligned(buf as *const ICMPV6_ECHO_REPLY_LH);
                    Some((r.Status, r.RoundTripTime))
                } else {
                    None
                }
            }
        }
    };
    if !h.discard {
        match result {
            Some((IP_SUCCESS, rtt)) => h.window.reply(rtt as f32),
            // Plazo vencido, destino inalcanzable u otro error: pérdida.
            _ => h.window.lost(),
        }
    }
    // SAFETY: evento válido.
    unsafe { ResetEvent(h.event) };
    h.pending = None;
    h.discard = false;
    true
}

fn send(handle: HANDLE, h: &mut Host, seq: u16) -> bool {
    let pkt = icmp::echo_request(h.addr.is_ipv6(), seq);
    let data = pkt[8..].as_ptr() as *const core::ffi::c_void;
    let size = icmp::PAYLOAD as u16;
    let buf = h.reply.as_mut_ptr() as *mut core::ffi::c_void;
    let timeout = PING_TIMEOUT.as_millis() as u32;
    // SAFETY: handle y evento válidos; el búfer vive en el montón hasta que el evento se señale
    // (no se reenvía ni se libera mientras `pending` esté puesto).
    let r = unsafe {
        match h.addr {
            IpAddr::V4(a) => IcmpSendEcho2(
                handle,
                h.event,
                None,
                std::ptr::null(),
                u32::from_ne_bytes(a.octets()),
                data,
                size,
                std::ptr::null(),
                buf,
                REPLY_BYTES,
                timeout,
            ),
            IpAddr::V6(a) => {
                let mut src: SOCKADDR_IN6 = std::mem::zeroed();
                src.sin6_family = AF_INET6;
                let mut dst: SOCKADDR_IN6 = std::mem::zeroed();
                dst.sin6_family = AF_INET6;
                dst.sin6_addr.u.Byte = a.octets();
                Icmp6SendEcho2(
                    handle,
                    h.event,
                    None,
                    std::ptr::null(),
                    &src,
                    &dst,
                    data,
                    size,
                    std::ptr::null(),
                    buf,
                    REPLY_BYTES,
                    timeout,
                )
            }
        }
    };
    // Con evento, lo normal es 0 + ERROR_IO_PENDING. Un valor distinto de 0 significa que ya
    // terminó: el evento queda señalado y se recoge en la próxima muestra.
    r != 0 || unsafe { GetLastError() } == ERROR_IO_PENDING
}

impl Source for Ping {
    fn id(&self) -> SourceId {
        SourceId::Ping
    }

    fn probe(&mut self, snap: &mut Snapshot) -> bool {
        // SAFETY: creación de handles; se comprueban antes de usarse y se cierran en Drop.
        unsafe {
            if self.hosts.iter().any(|h| h.addr.is_ipv4()) {
                self.v4 = IcmpCreateFile();
            }
            if self.hosts.iter().any(|h| h.addr.is_ipv6()) {
                self.v6 = Icmp6CreateFile();
            }
            for h in &mut self.hosts {
                // Evento de reinicio manual, inicialmente sin señalar.
                h.event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            }
        }
        snap.ping = self
            .hosts
            .iter()
            .map(|h| PingHost {
                host: h.addr.to_string(),
                ..Default::default()
            })
            .collect();
        (valid(self.v4) || valid(self.v6)) && self.hosts.iter().all(|h| valid(h.event))
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        let gap = self
            .last
            .is_some_and(|t| now.saturating_duration_since(t) > MAX_GAP);
        self.last = Some(now);
        for i in 0..self.hosts.len() {
            let handle = self.handle_for(self.hosts[i].addr);
            let h = &mut self.hosts[i];
            if h.pending.is_some() {
                if gap {
                    h.discard = true; // lo enviado antes de una suspensión no es pérdida de red
                }
                if !collect(h) {
                    continue; // aún en vuelo: el búfer está ocupado, no se reenvía
                }
            }
            if !valid(handle) {
                continue;
            }
            self.seq = self.seq.wrapping_add(1);
            if send(handle, h, self.seq) {
                h.pending = Some(now);
            } else {
                h.window.lost();
            }
        }
        for (h, o) in self.hosts.iter().zip(&mut out.ping) {
            let usable = valid(self.handle_for(h.addr));
            o.latency_ms = usable.then(|| h.window.latency_ms()).flatten();
            o.jitter_ms = usable.then(|| h.window.jitter_ms()).flatten();
            o.loss_pct = usable.then(|| h.window.loss_pct()).flatten();
        }
    }
}

impl Drop for Ping {
    fn drop(&mut self) {
        let wait = PING_TIMEOUT.as_millis() as u32 + 1000;
        for h in &self.hosts {
            if !valid(h.event) {
                continue;
            }
            // SAFETY: si hay un envío en vuelo, se espera a que el sistema termine de escribir
            // el búfer antes de liberarlo (como mucho el plazo del ping).
            unsafe {
                if h.pending.is_some() {
                    WaitForSingleObject(h.event, wait);
                }
                CloseHandle(h.event);
            }
        }
        // SAFETY: handles creados en probe(); se cierran una sola vez.
        unsafe {
            if valid(self.v4) {
                IcmpCloseHandle(self.v4);
            }
            if valid(self.v6) {
                IcmpCloseHandle(self.v6);
            }
        }
    }
}

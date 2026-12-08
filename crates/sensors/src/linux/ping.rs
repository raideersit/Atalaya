//! Ping en Linux con sockets ICMP sin privilegios (`SOCK_DGRAM`, `IPPROTO_ICMP`), sin root y sin
//! lanzar `ping`.
//!
//! Precisión sin despertares extra: el kernel sella cada respuesta con su hora de llegada
//! (`SO_TIMESTAMPNS`). Así la respuesta puede leerse en la muestra siguiente (5 s después) sin
//! perder precisión, y el hilo recolector no necesita despertarse cuando llega cada paquete.
//!
//! Detalle del kernel: activar los sellos es diferido (una tarea en cola). Un paquete que llega
//! antes de eso se sella al leerlo, no al llegar. Se detecta (sello posterior al inicio de la
//! lectura) y esa respuesta se descarta sin contarla: ni pérdida ni latencia inventada. En la
//! práctica solo le pasa a la primera respuesta de loopback; un host remoto tarda milisegundos.
//!
//! Requisito del sistema: el grupo del usuario debe estar en `net.ipv4.ping_group_range`
//! (Fedora y Ubuntu lo permiten a todos por defecto). Si no, el ping queda en N/D.

use std::mem::{size_of, size_of_val, zeroed};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Instant;

use atalaya_core::{PingHost, PingWindow, Snapshot, Source, SourceId, MAX_GAP, PING_TIMEOUT};

use crate::icmp;

/// `SO_TIMESTAMPNS` (= `SCM_TIMESTAMPNS`) de `asm-generic/socket.h`: 35 en x86_64 y aarch64.
/// La crate libc no lo exporta para glibc. En 64 bits entrega un `timespec` de 64 bits.
const SO_TIMESTAMPNS: libc::c_int = 35;

/// Respuestas que se leen como máximo por muestra (protege de una inundación de paquetes).
const MAX_DRAIN: usize = 64;

pub(super) struct Ping {
    hosts: Vec<Host>,
    v4: Option<OwnedFd>,
    v6: Option<OwnedFd>,
    seq: u16,
    last: Option<Instant>,
}

struct Host {
    addr: IpAddr,
    pending: Option<Pending>,
    window: PingWindow,
}

#[derive(Clone, Copy)]
struct Pending {
    seq: u16,
    /// Hora de envío en el mismo reloj que el sello del kernel (CLOCK_REALTIME), en ns.
    sent_ns: i128,
    sent: Instant,
}

impl Ping {
    pub(super) fn new(hosts: &[IpAddr]) -> Self {
        Self {
            hosts: hosts
                .iter()
                .map(|&addr| Host {
                    addr,
                    pending: None,
                    window: PingWindow::default(),
                })
                .collect(),
            v4: None,
            v6: None,
            seq: 0,
            last: None,
        }
    }

    fn socket_for(&self, addr: IpAddr) -> Option<&OwnedFd> {
        match addr {
            IpAddr::V4(_) => self.v4.as_ref(),
            IpAddr::V6(_) => self.v6.as_ref(),
        }
    }

    /// Lee todas las respuestas pendientes de un socket y las asigna a su envío.
    fn drain(&mut self, v6: bool) {
        let Some(fd) = (if v6 { &self.v6 } else { &self.v4 })
            .as_ref()
            .map(|f| f.as_raw_fd())
        else {
            return;
        };
        for _ in 0..MAX_DRAIN {
            let read_start = realtime_ns();
            let Some((from, seq, rx_ns)) = recv_reply(fd, v6) else {
                break;
            };
            let (Some(seq), Some(from)) = (seq, from) else {
                continue; // otro tipo de ICMP o un error de red ya consumido
            };
            let Some(h) = self
                .hosts
                .iter_mut()
                .find(|h| h.addr == from && h.pending.is_some_and(|p| p.seq == seq))
            else {
                continue; // respuesta tardía a un envío ya contado como perdido
            };
            let p = h.pending.take().expect("comprobado arriba");
            match rx_ns {
                // Sello de llegada real: anterior al momento en que se empezó a leer.
                Some(rx) if rx < read_start => h.window.reply((rx - p.sent_ns) as f32 / 1e6),
                // Sin sello, o sellado al leer: la respuesta llegó pero su tiempo es desconocido.
                // No es una pérdida ni hay un valor honesto que registrar.
                _ => {}
            }
        }
    }
}

fn realtime_ns() -> i128 {
    // SAFETY: clock_gettime con un timespec válido.
    let mut ts: libc::timespec = unsafe { zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut ts) };
    ts.tv_sec as i128 * 1_000_000_000 + ts.tv_nsec as i128
}

fn icmp_socket(v6: bool) -> Option<OwnedFd> {
    let (domain, proto) = if v6 {
        (libc::AF_INET6, libc::IPPROTO_ICMPV6)
    } else {
        (libc::AF_INET, libc::IPPROTO_ICMP)
    };
    // SAFETY: llamada al sistema sin punteros; el descriptor pasa a ser propiedad de OwnedFd.
    let fd = unsafe {
        libc::socket(
            domain,
            libc::SOCK_DGRAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            proto,
        )
    };
    if fd < 0 {
        return None;
    }
    // SAFETY: `fd` es un descriptor recién creado y válido.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let on: libc::c_int = 1;
    // SAFETY: opción entera con un puntero válido a `on`.
    let ok = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            SO_TIMESTAMPNS,
            &on as *const _ as *const libc::c_void,
            size_of::<libc::c_int>() as libc::socklen_t,
        )
    } == 0;
    ok.then_some(fd)
}

fn send_echo(fd: libc::c_int, addr: IpAddr, seq: u16) -> bool {
    let pkt = icmp::echo_request(addr.is_ipv6(), seq);
    // SAFETY: las estructuras de dirección se inicializan a cero y se rellenan; sendto recibe
    // punteros válidos con sus tamaños.
    let n = unsafe {
        match addr {
            IpAddr::V4(a) => {
                let mut sa: libc::sockaddr_in = zeroed();
                sa.sin_family = libc::AF_INET as libc::sa_family_t;
                sa.sin_addr.s_addr = u32::from_ne_bytes(a.octets());
                libc::sendto(
                    fd,
                    pkt.as_ptr() as *const libc::c_void,
                    pkt.len(),
                    0,
                    &sa as *const _ as *const libc::sockaddr,
                    size_of_val(&sa) as libc::socklen_t,
                )
            }
            IpAddr::V6(a) => {
                let mut sa: libc::sockaddr_in6 = zeroed();
                sa.sin6_family = libc::AF_INET6 as libc::sa_family_t;
                sa.sin6_addr.s6_addr = a.octets();
                libc::sendto(
                    fd,
                    pkt.as_ptr() as *const libc::c_void,
                    pkt.len(),
                    0,
                    &sa as *const _ as *const libc::sockaddr,
                    size_of_val(&sa) as libc::socklen_t,
                )
            }
        }
    };
    n == pkt.len() as isize
}

/// Una respuesta: (origen, secuencia si es un eco, sello del kernel en ns). `None` = no hay más.
#[allow(clippy::type_complexity)]
fn recv_reply(fd: libc::c_int, v6: bool) -> Option<(Option<IpAddr>, Option<u16>, Option<i128>)> {
    let mut buf = [0u8; 256];
    let mut ctrl = [0u64; 16];
    // SAFETY: estructuras POD; se inicializan a cero.
    let mut from: libc::sockaddr_storage = unsafe { zeroed() };
    let mut iov = libc::iovec {
        iov_base: buf.as_mut_ptr() as *mut libc::c_void,
        iov_len: buf.len(),
    };
    let mut msg: libc::msghdr = unsafe { zeroed() };
    msg.msg_name = &mut from as *mut _ as *mut libc::c_void;
    msg.msg_namelen = size_of_val(&from) as libc::socklen_t;
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = ctrl.as_mut_ptr() as *mut libc::c_void;
    msg.msg_controllen = size_of_val(&ctrl) as _;
    loop {
        // SAFETY: `msg` apunta a búferes válidos durante la llamada; el socket no bloquea.
        let n = unsafe { libc::recvmsg(fd, &mut msg, 0) };
        if n >= 0 {
            let n = n as usize;
            let mut rx = None;
            // SAFETY: se recorren los mensajes de control que el kernel escribió en `ctrl`.
            unsafe {
                let mut c = libc::CMSG_FIRSTHDR(&msg);
                while !c.is_null() {
                    if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == SO_TIMESTAMPNS {
                        let ts: libc::timespec =
                            std::ptr::read_unaligned(libc::CMSG_DATA(c) as *const libc::timespec);
                        rx = Some(ts.tv_sec as i128 * 1_000_000_000 + ts.tv_nsec as i128);
                    }
                    c = libc::CMSG_NXTHDR(&msg, c);
                }
            }
            let addr = sockaddr_ip(&from);
            return Some((addr, icmp::echo_reply_seq(v6, &buf[..n]), rx));
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EINTR) => continue,
            Some(libc::EAGAIN) => return None,
            // Un error ICMP pendiente (destino inalcanzable…) se consume y se sigue leyendo:
            // ese envío acabará contado como perdido por plazo.
            _ => return Some((None, None, None)),
        }
    }
}

fn sockaddr_ip(s: &libc::sockaddr_storage) -> Option<IpAddr> {
    // SAFETY: se reinterpreta según la familia que indica el propio kernel.
    unsafe {
        match s.ss_family as libc::c_int {
            libc::AF_INET => {
                let a = &*(s as *const _ as *const libc::sockaddr_in);
                Some(IpAddr::V4(Ipv4Addr::from(a.sin_addr.s_addr.to_ne_bytes())))
            }
            libc::AF_INET6 => {
                let a = &*(s as *const _ as *const libc::sockaddr_in6);
                Some(IpAddr::V6(Ipv6Addr::from(a.sin6_addr.s6_addr)))
            }
            _ => None,
        }
    }
}

impl Source for Ping {
    fn id(&self) -> SourceId {
        SourceId::Ping
    }

    fn probe(&mut self, snap: &mut Snapshot) -> bool {
        if self.hosts.iter().any(|h| h.addr.is_ipv4()) {
            self.v4 = icmp_socket(false);
        }
        if self.hosts.iter().any(|h| h.addr.is_ipv6()) {
            self.v6 = icmp_socket(true);
        }
        snap.ping = self
            .hosts
            .iter()
            .map(|h| PingHost {
                host: h.addr.to_string(),
                ..Default::default()
            })
            .collect();
        self.v4.is_some() || self.v6.is_some()
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        // Tras una suspensión del equipo, lo enviado antes no son pérdidas de la red.
        if self
            .last
            .is_some_and(|t| now.saturating_duration_since(t) > MAX_GAP)
        {
            for h in &mut self.hosts {
                h.pending = None;
            }
        }
        self.last = Some(now);

        self.drain(false);
        self.drain(true);

        let now_ns = realtime_ns();
        for i in 0..self.hosts.len() {
            let addr = self.hosts[i].addr;
            if let Some(p) = self.hosts[i].pending {
                if now.saturating_duration_since(p.sent) <= PING_TIMEOUT {
                    continue; // aún dentro de plazo: no se reenvía
                }
                self.hosts[i].window.lost();
                self.hosts[i].pending = None;
            }
            let Some(fd) = self.socket_for(addr).map(|f| f.as_raw_fd()) else {
                continue;
            };
            self.seq = self.seq.wrapping_add(1);
            let seq = self.seq;
            let ok = send_echo(fd, addr, seq);
            let h = &mut self.hosts[i];
            if ok {
                h.pending = Some(Pending {
                    seq,
                    sent_ns: now_ns,
                    sent: now,
                });
            } else {
                // Sin red (ENETUNREACH…): para el usuario es una pérdida.
                h.window.lost();
            }
        }

        for (h, o) in self.hosts.iter().zip(&mut out.ping) {
            let usable = self.socket_for(h.addr).is_some();
            o.latency_ms = usable.then(|| h.window.latency_ms()).flatten();
            o.jitter_ms = usable.then(|| h.window.jitter_ms()).flatten();
            o.loss_pct = usable.then(|| h.window.loss_pct()).flatten();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Ping real a la interfaz local: no depende de Internet. Si el sistema no permite sockets
    /// ICMP sin privilegios (ping_group_range), la prueba se omite.
    #[test]
    fn pings_loopback() {
        let mut p = Ping::new(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]);
        let mut s = Snapshot::default();
        if !p.probe(&mut s) {
            eprintln!("sockets ICMP no permitidos aquí: prueba omitida");
            return;
        }
        assert_eq!(s.ping[0].host, "127.0.0.1");
        // Deja que el kernel active los sellos de llegada (es diferido; ver el comentario del
        // módulo). Sin esto, en loopback la respuesta llega antes y se descartaría.
        std::thread::sleep(Duration::from_millis(20));
        let t0 = Instant::now();
        p.sample(t0, &mut s);
        assert_eq!(s.ping[0].latency_ms, None, "la primera muestra solo envía");
        std::thread::sleep(Duration::from_millis(50));
        p.sample(t0 + Duration::from_millis(600), &mut s);
        let rtt = s.ping[0].latency_ms.expect("loopback debe responder");
        assert!((0.0..50.0).contains(&rtt), "rtt {rtt} ms");
        assert_eq!(s.ping[0].loss_pct, Some(0.0));
    }

    #[test]
    fn unreachable_reply_times_out_as_loss() {
        // 192.0.2.1 (TEST-NET-1) no responde nunca.
        let mut p = Ping::new(&[IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1))]);
        let mut s = Snapshot::default();
        if !p.probe(&mut s) {
            return;
        }
        let t0 = Instant::now();
        p.sample(t0, &mut s);
        p.sample(t0 + Duration::from_secs(3), &mut s);
        assert_eq!(s.ping[0].loss_pct, Some(100.0));
        assert_eq!(s.ping[0].latency_ms, None);
    }

    #[test]
    fn long_gap_is_not_counted_as_loss() {
        let mut p = Ping::new(&[IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1))]);
        let mut s = Snapshot::default();
        if !p.probe(&mut s) {
            return;
        }
        let t0 = Instant::now();
        p.sample(t0, &mut s);
        // El equipo estuvo suspendido una hora.
        p.sample(t0 + Duration::from_secs(3600), &mut s);
        assert_eq!(s.ping[0].loss_pct, None);
    }

    #[test]
    fn reply_stamped_at_read_is_discarded_not_lost() {
        // Sin esperar: la primera respuesta de loopback puede llegar antes de que el kernel
        // active los sellos. Pase lo que pase, nunca debe contarse como pérdida.
        let mut p = Ping::new(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]);
        let mut s = Snapshot::default();
        if !p.probe(&mut s) {
            return;
        }
        let t0 = Instant::now();
        p.sample(t0, &mut s);
        std::thread::sleep(Duration::from_millis(30));
        p.sample(t0 + Duration::from_millis(600), &mut s);
        assert_ne!(s.ping[0].loss_pct, Some(100.0));
        if let Some(rtt) = s.ping[0].latency_ms {
            assert!(
                rtt < 25.0,
                "si hay latencia, debe ser la real (rtt {rtt} ms)"
            );
        }
    }

    #[test]
    fn pings_loopback_v6() {
        let mut p = Ping::new(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]);
        let mut s = Snapshot::default();
        if !p.probe(&mut s) {
            eprintln!("sockets ICMPv6 no permitidos aquí: prueba omitida");
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
        let t0 = Instant::now();
        p.sample(t0, &mut s);
        std::thread::sleep(Duration::from_millis(50));
        p.sample(t0 + Duration::from_millis(600), &mut s);
        // Sin IPv6 en loopback (desactivado en el sistema) el envío falla y cuenta como pérdida;
        // con IPv6, la latencia tiene que ser la real.
        if s.ping[0].loss_pct == Some(0.0) {
            let rtt = s.ping[0].latency_ms.expect("respuesta medida");
            assert!((0.0..25.0).contains(&rtt), "rtt {rtt} ms");
        }
    }
}

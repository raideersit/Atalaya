//! Paquetes ICMP de eco, sin E/S: se arman y se leen aquí y se prueban en cualquier sistema.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

/// Bytes de datos tras la cabecera ICMP (8 bytes). Paquete pequeño: 40 bytes de ICMP.
pub const PAYLOAD: usize = 32;
pub const PACKET: usize = 8 + PAYLOAD;

const ECHO_REQUEST_V4: u8 = 8;
const ECHO_REPLY_V4: u8 = 0;
const ECHO_REQUEST_V6: u8 = 128;
const ECHO_REPLY_V6: u8 = 129;

/// Petición de eco. En Linux el kernel pone el identificador y la suma de verificación de los
/// sockets ICMP sin privilegios; Windows arma el paquete él mismo y solo usa los datos.
pub fn echo_request(v6: bool, seq: u16) -> [u8; PACKET] {
    let mut p = [0u8; PACKET];
    p[0] = if v6 { ECHO_REQUEST_V6 } else { ECHO_REQUEST_V4 };
    p[6..8].copy_from_slice(&seq.to_be_bytes());
    let tag = b"atalaya-ping";
    p[8..8 + tag.len()].copy_from_slice(tag);
    p
}

/// Número de secuencia si `buf` es una respuesta de eco (cabecera ICMP en adelante).
pub fn echo_reply_seq(v6: bool, buf: &[u8]) -> Option<u16> {
    let want = if v6 { ECHO_REPLY_V6 } else { ECHO_REPLY_V4 };
    (buf.len() >= 8 && buf[0] == want && buf[1] == 0).then(|| u16::from_be_bytes([buf[6], buf[7]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_layout() {
        let p = echo_request(false, 0x1234);
        assert_eq!(p.len(), 40);
        assert_eq!((p[0], p[1]), (8, 0));
        assert_eq!(&p[6..8], &[0x12, 0x34]);
        assert_eq!(echo_request(true, 1)[0], 128);
    }

    #[test]
    fn reply_parsing() {
        let mut r = echo_request(false, 77);
        r[0] = 0;
        assert_eq!(echo_reply_seq(false, &r), Some(77));
        assert_eq!(echo_reply_seq(true, &r), None, "familia equivocada");
        r[0] = 3; // destino inalcanzable
        assert_eq!(echo_reply_seq(false, &r), None);
        assert_eq!(echo_reply_seq(false, &r[..4]), None);
        let mut r6 = echo_request(true, 9);
        r6[0] = 129;
        assert_eq!(echo_reply_seq(true, &r6), Some(9));
    }
}

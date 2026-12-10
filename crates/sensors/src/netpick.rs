//! Elección de la interfaz de red principal y formato de sus direcciones. Pura (sin llamadas al
//! sistema): la usan Linux (`getifaddrs`) y Windows (`GetAdaptersAddresses`) y se prueba sin red.
#![cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]

use std::net::{Ipv4Addr, Ipv6Addr};

use atalaya_core::NetInfo;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    pub ipv4: Option<Ipv4Addr>,
    pub ipv6: Vec<Ipv6Addr>,
    pub physical: bool,
}

/// Una dirección IPv6 de enlace local (`fe80::/10`): solo sirve dentro de la red local.
fn link_local(a: &Ipv6Addr) -> bool {
    a.segments()[0] & 0xffc0 == 0xfe80
}

/// Elige la interfaz principal y arma lo que se muestra. Pura: se prueba sin red.
pub fn pick(mut c: Vec<Candidate>) -> NetInfo {
    c.retain(|x| x.physical);
    c.sort_by(|a, b| a.name.cmp(&b.name));
    let best = c
        .iter()
        .find(|x| x.ipv4.is_some())
        .or_else(|| c.iter().find(|x| !x.ipv6.is_empty()));
    let Some(b) = best else {
        return NetInfo::default();
    };
    // IPv6: se prefiere una global; si solo hay de enlace local, esa.
    let v6 = b
        .ipv6
        .iter()
        .find(|a| !link_local(a))
        .or_else(|| b.ipv6.first());
    NetInfo {
        iface: Some(b.name.clone()),
        ipv4: b.ipv4.map(|a| a.to_string()),
        ipv6: v6.map(|a| a.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(name: &str, v4: Option<&str>, v6: &[&str], physical: bool) -> Candidate {
        Candidate {
            name: name.into(),
            ipv4: v4.map(|s| s.parse().unwrap()),
            ipv6: v6.iter().map(|s| s.parse().unwrap()).collect(),
            physical,
        }
    }

    #[test]
    fn picks_the_physical_interface_with_ipv4() {
        let n = pick(vec![
            cand("docker0", Some("172.17.0.1"), &[], false),
            cand("enp3s0", None, &["fe80::1"], true),
            cand(
                "wlo1",
                Some("10.129.62.25"),
                &["fe80::73ef:62c3:6866:660c"],
                true,
            ),
        ]);
        assert_eq!(n.iface.as_deref(), Some("wlo1"));
        assert_eq!(n.ipv4.as_deref(), Some("10.129.62.25"));
        assert_eq!(n.ipv6.as_deref(), Some("fe80::73ef:62c3:6866:660c"));
    }

    #[test]
    fn prefers_a_global_ipv6_over_link_local() {
        let n = pick(vec![cand(
            "wlo1",
            Some("192.168.1.5"),
            &["fe80::1", "2800:300:1:2::5"],
            true,
        )]);
        assert_eq!(n.ipv6.as_deref(), Some("2800:300:1:2::5"));
    }

    #[test]
    fn nothing_physical_is_nd() {
        assert_eq!(
            pick(vec![cand("lo", Some("127.0.0.1"), &[], false)]),
            NetInfo::default()
        );
        assert_eq!(pick(Vec::new()), NetInfo::default());
    }

    #[test]
    fn falls_back_to_ipv6_only() {
        let n = pick(vec![cand("enp3s0", None, &["fe80::2"], true)]);
        assert_eq!((n.iface.as_deref(), n.ipv4), (Some("enp3s0"), None));
        assert_eq!(n.ipv6.as_deref(), Some("fe80::2"));
    }
}

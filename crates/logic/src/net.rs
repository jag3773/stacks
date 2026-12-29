//! Addresses on the network, read from their text alone.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The host is this computer or one of the local network: a page of the web has no reason to send there, where
/// a router or another program would answer it.
// ponytail: a public name that leads to such an address is not known without asking for it.
pub fn is_nearby(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
    match host.parse() {
        Ok(IpAddr::V4(ip)) => is_nearby_v4(ip),
        Ok(IpAddr::V6(ip)) => is_nearby_v6(ip),
        Err(_) => host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local"),
    }
}

fn is_nearby_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.octets()[0] == 0
}

fn is_nearby_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || first & 0xfe00 == 0xfc00
        || first & 0xffc0 == 0xfe80
        || ip.to_ipv4_mapped().is_some_and(is_nearby_v4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_network_is_told_from_the_web() {
        let near = "localhost LOCALHOST. a.localhost nas.local 127.0.0.1 127.9.9.9 0.0.0.0 10.1.2.3 172.16.0.1 \
                    192.168.1.1 169.254.169.254 [::1] :: fd00::1 [fe80::1] ::ffff:127.0.0.1";
        for host in near.split_whitespace() {
            assert!(is_nearby(host), "{host}");
        }
        for host in "example.org localhost.org 8.8.8.8 172.32.0.1 [2001:db8::1] ::ffff:8.8.8.8 local".split(' ') {
            assert!(!is_nearby(host), "{host}");
        }
    }
}

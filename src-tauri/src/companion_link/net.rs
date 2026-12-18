//! Where the link may listen (arch §B), tailnet half. WP5 adds the trusted-Wi-Fi half.
//!
//! ⚠️ **Never `0.0.0.0`, never `::`.** The listener binds exactly one address: the
//! `100.64.0.0/10` (CGNAT) address Tailscale assigns on a `utun*` interface. If there is none,
//! nothing listens and the Phone sheet says so.

use std::net::{IpAddr, Ipv4Addr};

/// One interface address, as `getifaddrs` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct IfAddr {
    pub name: String,
    pub addr: IpAddr,
}

/// True for `100.64.0.0/10`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
fn in_cgnat(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    o[0] == 100 && (o[1] & 0b1100_0000) == 64
}

/// The tailnet address: the first IPv4 in `100.64.0.0/10` on an interface named `utun*`.
/// Pure, so the rule is tested on captured-shaped input.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn pick_tailnet_addr(ifaces: &[IfAddr]) -> Option<Ipv4Addr> {
    ifaces.iter().find_map(|i| match i.addr {
        IpAddr::V4(v4) if i.name.starts_with("utun") && in_cgnat(v4) => Some(v4),
        _ => None,
    })
}

/// The machine's interface addresses (IPv4 and IPv6), via `getifaddrs`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn interface_addrs() -> Vec<IfAddr> {
    let mut out = Vec::new();
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs allocates a list we free with freeifaddrs below; we only read it.
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return out;
    }
    let mut cur = head;
    while !cur.is_null() {
        // SAFETY: `cur` is a node of the list getifaddrs returned and has not been freed.
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;
        if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
            continue;
        }
        // SAFETY: ifa_name is a NUL-terminated C string owned by the list.
        let name = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: ifa_addr is non-null and points to a sockaddr whose family says its layout.
        let family = i32::from(unsafe { (*ifa.ifa_addr).sa_family });
        let addr = match family {
            libc::AF_INET => {
                // SAFETY: family AF_INET means the sockaddr is a sockaddr_in.
                let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
                IpAddr::V4(Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)))
            }
            libc::AF_INET6 => {
                // SAFETY: family AF_INET6 means the sockaddr is a sockaddr_in6.
                let sin6 = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in6) };
                IpAddr::V6(std::net::Ipv6Addr::from(sin6.sin6_addr.s6_addr))
            }
            _ => continue,
        };
        out.push(IfAddr { name, addr });
    }
    // SAFETY: `head` came from a successful getifaddrs and is freed exactly once.
    unsafe { libc::freeifaddrs(head) };
    out
}

/// The machine's tailnet address now, if Tailscale is up.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn current_tailnet_addr() -> Option<IpAddr> {
    pick_tailnet_addr(&interface_addrs()).map(IpAddr::V4)
}

/// THE bind decision (arch §B): the listener exists iff the link is on AND (a phone is paired OR
/// the pairing sheet is open) AND the link key is readable (§C: an unreadable key never binds).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn should_listen(enabled: bool, paired: bool, pairing_open: bool, key_readable: bool) -> bool {
    enabled && (paired || pairing_open) && key_readable
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ifa(name: &str, addr: &str) -> IfAddr {
        IfAddr {
            name: name.into(),
            addr: addr.parse().expect("addr"),
        }
    }

    #[test]
    fn tailnet_finder_takes_only_a_cgnat_v4_on_a_utun_interface() {
        // Placeholder addresses only (this repo is public).
        let ifaces = vec![
            ifa("lo0", "127.0.0.1"),
            ifa("en0", "192.0.2.10"),
            ifa("en0", "100.64.0.9"),    // CGNAT, but not a utun
            ifa("utun0", "fe80::1"),     // utun, but v6
            ifa("utun2", "100.128.0.1"), // utun, outside /10
            ifa("utun3", "100.80.0.5"),
        ];
        assert_eq!(
            pick_tailnet_addr(&ifaces),
            Some("100.80.0.5".parse().expect("v4"))
        );
        assert_eq!(pick_tailnet_addr(&ifaces[..5]), None);
        assert_eq!(pick_tailnet_addr(&[ifa("utun1", "0.0.0.0")]), None);
        assert_eq!(pick_tailnet_addr(&[]), None);
    }

    #[test]
    fn cgnat_bounds_are_100_64_to_100_127() {
        assert!(in_cgnat("100.64.0.0".parse().expect("v4")));
        assert!(in_cgnat("100.127.255.255".parse().expect("v4")));
        assert!(!in_cgnat("100.63.255.255".parse().expect("v4")));
        assert!(!in_cgnat("100.128.0.0".parse().expect("v4")));
    }

    #[test]
    fn interface_addrs_reads_the_real_table() {
        // Every Mac has loopback; this proves the FFI walk, not any particular network.
        assert!(interface_addrs()
            .iter()
            .any(|i| i.addr == IpAddr::V4(Ipv4Addr::LOCALHOST)));
    }

    #[test]
    fn bind_decision_table() {
        // (enabled, paired, pairing_open, key_readable) -> listen
        let rows = [
            ((false, false, false, false), false),
            ((false, true, true, true), false),  // off: never
            ((true, false, false, true), false), // on, unpaired, sheet closed
            ((true, true, false, true), true),
            ((true, false, true, true), true),
            ((true, true, true, true), true),
            ((true, true, false, false), false), // unreadable key: never
            ((true, false, true, false), false),
        ];
        for ((e, p, o, k), want) in rows {
            assert_eq!(should_listen(e, p, o, k), want, "{e} {p} {o} {k}");
        }
    }
}

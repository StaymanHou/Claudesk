//! Where the link may listen (arch §B): the tailnet address, and (WP5) the trusted local network.
//!
//! ⚠️ **Never `0.0.0.0`, never `::`.** Each listener binds exactly one address:
//! - **tailnet:** the `100.64.0.0/10` (CGNAT) address Tailscale assigns on a `utun*` interface;
//! - **Wi-Fi (WP5):** the IPv4 address of the primary network service, and only while that network
//!   is trusted ([`should_listen_wifi`]).
//!
//! **A local network's identity is the SHA-256 of its gateway's MAC alone** (operator,
//! 2026-12-21): a phone hotspot may pick a new subnet on every start, so the subnet is shown,
//! never compared. The hash is an identifier, not a secret; the gate is the pinned handshake.
//!
//! ⚠️ **Where the MAC comes from: configd, NEVER the ARP table.** macOS hides the ARP table from a
//! process without Local Network permission (`arp -an` lists nothing, `arp -n <gw>` says "no
//! entry"), and Claudesk is such a process; a shell check passes only because the shell inherits
//! its host app's permission (WP5 verify-self, 2026-12-21). configd publishes the primary service's
//! `NetworkSignature` (`IPv4.Router=…;IPv4.RouterHardwareAddress=<mac>`) in the SCDynamicStore,
//! readable with no permission; [`read_local_network`] reads it through `/usr/sbin/scutil`. Never
//! CoreWLAN or the SSID (Location Services).

use std::net::{IpAddr, Ipv4Addr};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::subprocess::run_captured;

/// One interface address, as `getifaddrs` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfAddr {
    pub name: String,
    pub addr: IpAddr,
}

/// The local network the Mac is on now: the primary service's interface, its IPv4 address, the
/// subnet that address sits in, and the gateway MAC's hash (the network's identity).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalNetwork {
    pub iface: String,
    pub addr: Ipv4Addr,
    /// `a.b.c.d/len`, the network address of `addr`. Shown, never compared.
    pub subnet: String,
    /// SHA-256 of the normalized gateway MAC, lowercase hex.
    pub id: String,
}

/// True for `100.64.0.0/10`.
fn in_cgnat(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    o[0] == 100 && (o[1] & 0b1100_0000) == 64
}

/// The tailnet address: the first IPv4 in `100.64.0.0/10` on an interface named `utun*`.
/// Pure, so the rule is tested on captured-shaped input.
pub fn pick_tailnet_addr(ifaces: &[IfAddr]) -> Option<Ipv4Addr> {
    ifaces.iter().find_map(|i| match i.addr {
        IpAddr::V4(v4) if i.name.starts_with("utun") && in_cgnat(v4) => Some(v4),
        _ => None,
    })
}

/// The value of `key : value` at the top level of a `scutil` `show` dictionary.
fn scutil_field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let (k, v) = l.trim().split_once(" : ")?;
        (k == key).then_some(v.trim())
    })
}

/// The first element of a `key : <array> { 0 : value }` in a `scutil` `show` dictionary.
fn scutil_first(text: &str, key: &str) -> Option<String> {
    let mut lines = text
        .lines()
        .skip_while(|l| l.trim() != format!("{key} : <array> {{"));
    lines.next()?;
    let (idx, v) = lines.next()?.trim().split_once(" : ")?;
    (idx == "0").then(|| v.trim().to_string())
}

/// From `show State:/Network/Global/IPv4`: the primary service's id. ⚠️ Only an id made of
/// letters, digits and `-` (a UUID) is returned, since it is spliced into the next `scutil` line.
pub fn parse_primary_service(global: &str) -> Option<String> {
    let id = scutil_field(global, "PrimaryService")?;
    let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    ok.then(|| id.to_string())
}

/// A MAC normalized to six lowercase two-digit octets (macOS may print `0:1b:…`). `None` for
/// anything that is not a usable MAC (all zeros, broadcast, wrong shape).
pub fn normalize_mac(raw: &str) -> Option<String> {
    let octets: Vec<&str> = raw.split(':').collect();
    if octets.len() != 6 {
        return None;
    }
    let mut bytes = [0u8; 6];
    for (b, o) in bytes.iter_mut().zip(&octets) {
        if o.is_empty() || o.len() > 2 {
            return None;
        }
        *b = u8::from_str_radix(o, 16).ok()?;
    }
    if bytes == [0; 6] || bytes == [0xff; 6] {
        return None;
    }
    Some(
        bytes
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(":"),
    )
}

/// A network's identity from its gateway's normalized MAC.
pub fn network_id(mac: &str) -> String {
    Sha256::digest(mac.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `addr` masked by `mask`, as `a.b.c.d/len`. `None` for a non-contiguous mask.
fn subnet_of(addr: Ipv4Addr, mask: Ipv4Addr) -> Option<String> {
    let m = u32::from(mask);
    let len = m.leading_ones();
    if m.checked_shl(len).unwrap_or(0) != 0 {
        return None;
    }
    Some(format!("{}/{len}", Ipv4Addr::from(u32::from(addr) & m)))
}

/// The local network from the primary service's `show State:/Network/Service/<id>/IPv4`. Pure,
/// so the whole rule is tested on captured-shaped input. `None` when any part is missing: no
/// router MAC in the `NetworkSignature`, an interface named `utun*` (a Tailscale exit node or a
/// VPN: no local network to trust), or no IPv4 address / subnet mask.
pub fn local_network_from(service: &str) -> Option<LocalNetwork> {
    let signature = scutil_field(service, "NetworkSignature")?;
    let raw_mac = signature
        .split(';')
        .find_map(|part| part.strip_prefix("IPv4.RouterHardwareAddress="))?;
    let mac = normalize_mac(raw_mac)?;
    let iface = scutil_field(service, "InterfaceName")?.to_string();
    if iface.is_empty() || iface.starts_with("utun") {
        return None;
    }
    let addr: Ipv4Addr = scutil_first(service, "Addresses")?.parse().ok()?;
    let mask: Ipv4Addr = scutil_first(service, "SubnetMasks")?.parse().ok()?;
    if addr.is_loopback() || addr.is_unspecified() {
        return None;
    }
    Some(LocalNetwork {
        subnet: subnet_of(addr, mask)?,
        iface,
        addr,
        id: network_id(&mac),
    })
}

/// How long one `scutil` may take (it answers in milliseconds). ⚠️ The poll awaits each reading, so
/// without a limit a stuck `scutil` or configd also stopped the pairing-code expiry, the keychain
/// retry and the tailnet follow.
const SCUTIL_TIMEOUT_MS: u64 = 2_000;

/// `scutil`'s `show <key>`, run by ABSOLUTE path (a GUI-launched app has a minimal PATH); `None`
/// when it fails to run, exits non-zero or outlives [`SCUTIL_TIMEOUT_MS`].
fn scutil_show(key: &str) -> Option<String> {
    show_with(Command::new("/usr/sbin/scutil"), key, SCUTIL_TIMEOUT_MS)
}

/// [`scutil_show`]'s body over a given program (a test passes one that never exits). A timeout
/// kills and reaps the child ([`run_captured`]).
fn show_with(cmd: Command, key: &str, timeout_ms: u64) -> Option<String> {
    run_captured(cmd, &format!("show {key}\n"), timeout_ms).ok()
}

/// The network could not be read: `scutil` failed or hit [`SCUTIL_TIMEOUT_MS`]. ⚠️ NOT "no
/// network": acting on it as one would drop the phone's Wi-Fi session and end a temporary trust.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkUnread;

/// The local network now (`Ok(None)`: the Mac is on none). ⚠️ Spawns `scutil` twice: call it on a
/// blocking worker, never on the main thread and never while holding the controller's state lock
/// (`commands::install`'s poll).
pub fn read_local_network() -> Result<Option<LocalNetwork>, NetworkUnread> {
    let global = scutil_show("State:/Network/Global/IPv4").ok_or(NetworkUnread)?;
    let Some(service) = parse_primary_service(&global) else {
        return Ok(None);
    };
    let service = scutil_show(&format!("State:/Network/Service/{service}/IPv4"));
    Ok(local_network_from(&service.ok_or(NetworkUnread)?))
}

/// THE Wi-Fi half of the bind decision: the Wi-Fi listener exists iff the link would listen at
/// all ([`should_listen`]) AND the current local network is trusted.
pub fn should_listen_wifi(listen: bool, network_trusted: bool) -> bool {
    listen && network_trusted
}

/// A change the poll must act on (arch §B: drop the Wi-Fi listener FIRST, then re-evaluate): a
/// different gateway, interface, address or subnet, or a network appearing or disappearing.
pub fn network_changed(before: Option<&LocalNetwork>, now: Option<&LocalNetwork>) -> bool {
    before != now
}

/// The machine's interface addresses (IPv4 and IPv6), via `getifaddrs`.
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
pub fn current_tailnet_addr() -> Option<IpAddr> {
    pick_tailnet_addr(&interface_addrs()).map(IpAddr::V4)
}

/// THE bind decision (arch §B): the listener exists iff the link is on AND (a phone is paired OR
/// the pairing sheet is open) AND the link key is readable (§C: an unreadable key never binds).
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

    // Captured-shaped `scutil` output (macOS 26, 2026-12-21). ⚠️ Placeholders only (this repo is
    // public): documentation addresses (192.0.2.x, 198.51.100.x) and locally-administered MACs.
    const GLOBAL: &str = "<dictionary> {\n  PrimaryInterface : en1\n  PrimaryService : 00000000-AAAA-4BBB-8CCC-000000000001\n  Router : 192.0.2.1\n}\n";
    const SERVICE: &str = "<dictionary> {\n  ARPResolvedHardwareAddress : 2:0:0:a:b:c\n  ARPResolvedIPAddress : 192.0.2.1\n  AdditionalRoutes : <array> {\n    0 : <dictionary> {\n      DestinationAddress : 192.0.2.10\n      SubnetMask : 255.255.255.255\n    }\n  }\n  Addresses : <array> {\n    0 : 192.0.2.10\n  }\n  ConfirmedInterfaceName : en1\n  InterfaceName : en1\n  NetworkSignature : IPv4.Router=192.0.2.1;IPv4.RouterHardwareAddress=2:0:0:a:b:c\n  NetworkSignatureHash : <data> 0x00\n  Router : 192.0.2.1\n  SubnetMasks : <array> {\n    0 : 255.255.255.0\n  }\n}\n";

    #[test]
    fn the_primary_services_signature_is_the_local_network() {
        let n = local_network_from(SERVICE).expect("network");
        assert_eq!(n.iface, "en1");
        assert_eq!(n.addr, "192.0.2.10".parse::<Ipv4Addr>().expect("v4"));
        assert_eq!(n.subnet, "192.0.2.0/24");
        // The id is the hash of the NORMALIZED router MAC (macOS may drop leading zeros).
        assert_eq!(n.id, network_id("02:00:00:0a:0b:0c"));
        assert_eq!(n.id.len(), 64);
        assert_eq!(
            parse_primary_service(GLOBAL).as_deref(),
            Some("00000000-AAAA-4BBB-8CCC-000000000001")
        );
    }

    #[test]
    fn the_identity_is_the_gateway_mac_alone_not_the_subnet() {
        // The same router on a new subnet (a hotspot restarted) is the SAME network.
        let moved = SERVICE
            .replace("192.0.2.", "198.51.100.")
            .replace("255.255.255.0", "255.255.0.0");
        let a = local_network_from(SERVICE).expect("a");
        let b = local_network_from(&moved).expect("b");
        assert_eq!(a.id, b.id);
        assert_ne!(a.subnet, b.subnet);
        // A different router MAC is a different network.
        let other =
            local_network_from(&SERVICE.replace("=2:0:0:a:b:c", "=2:0:0:a:b:d")).expect("other");
        assert_ne!(a.id, other.id);
    }

    #[test]
    fn the_mac_comes_from_the_signature_not_the_arp_resolved_field() {
        // Only the NetworkSignature's router MAC counts: changing the ARP-resolved one alone
        // changes nothing, and with no signature there is no network.
        let arp_only = SERVICE.replace(
            "ARPResolvedHardwareAddress : 2:0:0:a:b:c",
            "ARPResolvedHardwareAddress : 2:0:0:a:b:e",
        );
        assert_eq!(local_network_from(&arp_only), local_network_from(SERVICE));
        let unsigned: String = SERVICE
            .lines()
            .filter(|l| !l.contains("NetworkSignature :"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(local_network_from(&unsigned), None);
    }

    #[test]
    fn every_no_network_case_is_none() {
        // Positive control: the full capture IS a network, so each None below is its own rule.
        assert!(local_network_from(SERVICE).is_some(), "control");
        // A primary service through a utun (exit node / VPN), with everything else usable.
        assert_eq!(
            local_network_from(&SERVICE.replace("InterfaceName : en1", "InterfaceName : utun4")),
            None
        );
        // A signature without a router MAC (an interface route / point-to-point).
        assert_eq!(
            local_network_from(&SERVICE.replace(";IPv4.RouterHardwareAddress=2:0:0:a:b:c", "")),
            None
        );
        // An unusable MAC.
        assert_eq!(
            local_network_from(&SERVICE.replace("=2:0:0:a:b:c", "=0:0:0:0:0:0")),
            None
        );
        // No address, or no mask.
        assert_eq!(
            local_network_from(&SERVICE.replace("Addresses : <array> {", "Elsewhere : <array> {")),
            None
        );
        assert_eq!(
            local_network_from(
                &SERVICE.replace("SubnetMasks : <array> {", "Elsewhere : <array> {")
            ),
            None
        );
        // A broken mask.
        assert_eq!(
            local_network_from(&SERVICE.replace("255.255.255.0", "255.0.255.0")),
            None
        );
        // Nothing at all (scutil printed "No such key").
        assert_eq!(local_network_from("  No such key\n"), None);
        // No primary service, or an id that is not a plain UUID (never spliced into scutil).
        assert_eq!(parse_primary_service("<dictionary> {\n}\n"), None);
        assert_eq!(
            parse_primary_service(
                &GLOBAL.replace("00000000-AAAA-4BBB-8CCC-000000000001", "x;show/Setup:")
            ),
            None
        );
        assert_eq!(
            parse_primary_service(&GLOBAL.replace("00000000-AAAA-4BBB-8CCC-000000000001", "a b")),
            None
        );
    }

    #[test]
    fn macs_are_normalized_and_unusable_ones_refused() {
        assert_eq!(
            normalize_mac("2:0:0:a:b:c").as_deref(),
            Some("02:00:00:0a:0b:0c")
        );
        assert_eq!(
            normalize_mac("02:00:00:0A:0B:0C").as_deref(),
            Some("02:00:00:0a:0b:0c")
        );
        assert_eq!(normalize_mac("0:0:0:0:0:0"), None);
        assert_eq!(normalize_mac("ff:ff:ff:ff:ff:ff"), None);
        assert_eq!(normalize_mac("2:0:0:a:b"), None);
        assert_eq!(normalize_mac("2:0:0:a:b:zz"), None);
        assert_eq!(normalize_mac("2:0:0:a:b:100"), None);
        assert_eq!(normalize_mac(""), None);
    }

    #[test]
    fn subnets_are_masked_and_a_broken_mask_is_refused() {
        let a: Ipv4Addr = "192.0.2.200".parse().expect("v4");
        assert_eq!(
            subnet_of(a, "255.255.255.192".parse().expect("m")).as_deref(),
            Some("192.0.2.192/26")
        );
        assert_eq!(
            subnet_of(a, "255.255.255.0".parse().expect("m")).as_deref(),
            Some("192.0.2.0/24")
        );
        assert_eq!(subnet_of(a, "255.0.255.0".parse().expect("m")), None);
    }

    #[test]
    fn wifi_bind_decision_and_change_tables() {
        for ((listen, trusted), want) in [
            ((false, false), false),
            ((false, true), false), // the link would not listen at all: never
            ((true, false), false), // untrusted network: never
            ((true, true), true),
        ] {
            assert_eq!(
                should_listen_wifi(listen, trusted),
                want,
                "{listen} {trusted}"
            );
        }
        let a = local_network_from(SERVICE);
        let moved = local_network_from(&SERVICE.replace("0 : 192.0.2.10", "0 : 192.0.2.11"));
        let other = local_network_from(&SERVICE.replace("=2:0:0:a:b:c", "=2:0:0:a:b:d"));
        assert!(!network_changed(a.as_ref(), a.clone().as_ref()));
        assert!(
            network_changed(a.as_ref(), moved.as_ref()),
            "same gateway, new address"
        );
        assert!(network_changed(a.as_ref(), other.as_ref()), "new gateway");
        assert!(network_changed(a.as_ref(), None), "network gone");
        assert!(network_changed(None, a.as_ref()), "network appeared");
        assert!(!network_changed(None, None));
    }

    #[test]
    fn scutil_is_spawned_by_absolute_path_with_the_key_on_stdin() {
        // The real spawn → stdin → wait path, on a key no machine has (so the answer does not
        // depend on this Mac's network): scutil answers "No such key", exit 0, and that text is
        // no network. A broken spawn, a stdin never written or a wrong path returns `None`.
        let out = scutil_show("State:/Network/Claudesk/NoSuchKey").expect("scutil ran");
        assert!(out.contains("No such key"), "{out}");
        assert_eq!(local_network_from(&out), None);
    }

    #[test]
    fn a_stuck_scutil_is_given_up_on_at_the_limit() {
        let mut stuck = Command::new("/bin/sleep");
        stuck.arg("20");
        let t = std::time::Instant::now();
        assert_eq!(show_with(stuck, "State:/Network/Global/IPv4", 200), None);
        assert!(
            t.elapsed() < std::time::Duration::from_secs(5),
            "waited {:?}",
            t.elapsed()
        );
    }

    #[test]
    #[ignore = "reads THIS Mac's live configd state; run by hand: cargo test --lib live_local_network -- --ignored"]
    fn live_local_network_reads_with_no_permission() {
        // Prints only whether a network was found, never its values (public repo).
        eprintln!(
            "local network found: {}",
            matches!(read_local_network(), Ok(Some(_)))
        );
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

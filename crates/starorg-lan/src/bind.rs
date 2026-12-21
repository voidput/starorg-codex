//! Which address the server may bind, and which peers it answers.
//!
//! The LAN view is for devices at home: it binds a private IPv4 address of this PC
//! (RFC 1918: 10/8, 172.16/12, 192.168/16) and nothing else. Unspecified (`0.0.0.0`, which
//! would listen on every network, a VPN or a public one included), loopback, link-local,
//! shared (CGNAT), globally routable and every IPv6 address are refused. A router port
//! forward still cannot expose it: peers must come from a private range too.

use std::net::{IpAddr, Ipv4Addr};

/// Why an address may not be bound (the text is shown to the user).
pub fn bind_allowed(ip: IpAddr) -> Result<(), String> {
    let IpAddr::V4(v4) = ip else {
        return Err("only an IPv4 address of a home network can be used".into());
    };
    if v4.is_unspecified() {
        return Err("0.0.0.0 would listen on every network; pick one home network address".into());
    }
    if v4.is_loopback() {
        return Err("a loopback address cannot be reached from another device".into());
    }
    if !is_private(v4) {
        return Err(format!(
            "{v4} is not a home network address (10.x, 172.16-31.x or 192.168.x)"
        ));
    }
    Ok(())
}

/// RFC 1918 only (not link-local, not shared address space, not documentation ranges).
fn is_private(v4: Ipv4Addr) -> bool {
    let [a, b, ..] = v4.octets();
    a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168)
}

/// Whether a peer gets an answer. A server bound to loopback (tests only) answers loopback
/// peers only; a LAN server answers private IPv4 peers only (an IPv4-mapped IPv6 source is
/// read as its IPv4 address).
pub fn peer_allowed(bind: IpAddr, peer: IpAddr) -> bool {
    let peer = match peer {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => return false,
        },
        v4 => v4,
    };
    if bind.is_loopback() {
        return peer.is_loopback();
    }
    matches!(peer, IpAddr::V4(v4) if is_private(v4))
}

//! The address check every connection goes through (spec section 9, "Every connection is
//! checked"; threat model R16, enforcement point 4).
//!
//! [`check_target`] resolves the host name of a relay address, sorts **every** answer into
//! [`AddrClass::Public`], [`AddrClass::Private`] (private and link-local) or
//! [`AddrClass::Loopback`], and hands back only the addresses it checked. The WebSocket, the
//! two POSTs and the two GETs of this crate connect to those addresses and nothing else, with
//! the typed host name for TLS (SNI and the certificate name) and the `Host` header. No second
//! lookup happens between the check and the connection.
//!
//! Refused whatever the user confirmed: unspecified and multicast answers, the reserved
//! ranges, a plain `ws://`/`http://` address whose answer is not loopback, and the app's own
//! ports as the caller lists them at that moment ([`Refusal`]). An answer in a class the
//! caller has not confirmed for this address refuses the whole name ([`CheckError::NotConfirmed`]):
//! one public and one private record is not public.

use starorg_share::RelayAddress;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

/// Most addresses kept from one answer (ureq keeps 16 as well).
pub const MAX_ADDRS: usize = 16;

/// The class of one resolved address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddrClass {
    Public,
    /// Private (RFC 1918, unique local), shared (100.64.0.0/10), link-local and the other
    /// local-only ranges.
    Private,
    Loopback,
}

/// Why an address is refused whatever the user confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("the address resolves to an unspecified address")]
    Unspecified,
    #[error("the address resolves to a multicast address")]
    Multicast,
    #[error("the address resolves to a reserved or broadcast address")]
    Reserved,
    #[error("an unencrypted address must resolve to this computer only")]
    Insecure,
    #[error("the address uses one of this app's own ports")]
    OwnPort,
    /// Only in strict mode ([`Policy::NAMED`]).
    #[error("the address is not a public one")]
    NotPublic,
}

/// The classes beyond public the user has confirmed for this address (one more confirm in host
/// UI each, section 6). Public needs no confirm.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Confirmed {
    pub private: bool,
    pub loopback: bool,
}

impl Confirmed {
    /// Only public answers.
    pub const PUBLIC_ONLY: Self = Self {
        private: false,
        loopback: false,
    };

    pub fn allows(self, class: AddrClass) -> bool {
        match class {
            AddrClass::Public => true,
            AddrClass::Private => self.private,
            AddrClass::Loopback => self.loopback,
        }
    }

    fn add(&mut self, class: AddrClass) {
        match class {
            AddrClass::Public => {}
            AddrClass::Private => self.private = true,
            AddrClass::Loopback => self.loopback = true,
        }
    }
}

/// What the caller knows at the moment of a connection: the classes confirmed for this
/// address, and the app's own ports now (bridge, MCP, LAN view, overlay, the game's port).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Policy {
    pub confirmed: Confirmed,
    pub own_ports: Vec<u16>,
    /// For a host a plugin names in its manifest: every answer must be a plain public address.
    /// Nothing can be confirmed, and an IPv6 address that stands for an IPv4 one is refused
    /// whatever it stands for.
    pub strict: bool,
}

impl Policy {
    /// The one policy for named hosts.
    pub const NAMED: Self = Self {
        confirmed: Confirmed::PUBLIC_ONLY,
        own_ports: Vec::new(),
        strict: true,
    };
}

/// Where a connection should go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target<'a> {
    /// A name or an address; an IPv6 address in brackets.
    pub host: &'a str,
    pub port: u16,
    /// Over TLS.
    pub secure: bool,
}

impl<'a> From<&'a RelayAddress> for Target<'a> {
    fn from(relay: &'a RelayAddress) -> Self {
        Self {
            host: relay.host(),
            port: port_of(relay),
            secure: relay.is_secure(),
        }
    }
}

/// Why nothing was connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CheckError {
    /// The name lookup failed, timed out or gave no address.
    #[error("the relay's name could not be looked up")]
    Lookup,
    /// An answer is in a class the user has not confirmed for this address: the page asks.
    /// Holds the classes that need a confirm.
    #[error("the relay's address needs a confirm first")]
    NotConfirmed(Confirmed),
    #[error(transparent)]
    Refused(Refusal),
}

impl CheckError {
    /// The `http_failed` class of section 4 (`network`, `address_not_confirmed`,
    /// `address_refused`).
    pub fn code(self) -> &'static str {
        match self {
            Self::Lookup => "network",
            Self::NotConfirmed(_) => "address_not_confirmed",
            Self::Refused(_) => "address_refused",
        }
    }
}

/// A name lookup. The app uses [`SystemResolver`]; tests stub it.
pub trait Resolve: Send + Sync + 'static {
    /// Every address `host` resolves to. `port` is only a hint for the system call.
    fn lookup(&self, host: &str, port: u16) -> std::io::Result<Vec<IpAddr>>;
}

/// The operating system's resolver.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemResolver;

impl Resolve for SystemResolver {
    fn lookup(&self, host: &str, port: u16) -> std::io::Result<Vec<IpAddr>> {
        Ok((host, port).to_socket_addrs()?.map(|a| a.ip()).collect())
    }
}

/// Addresses that passed [`check_target`]: the only ones a connection may use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    addrs: Vec<SocketAddr>,
}

impl Checked {
    pub fn addrs(&self) -> &[SocketAddr] {
        &self.addrs
    }

    #[cfg(test)]
    pub(crate) fn only(addr: SocketAddr) -> Self {
        Self { addrs: vec![addr] }
    }
}

/// The port a relay address connects to (its own, or 443 / 80).
pub fn port_of(relay: &RelayAddress) -> u16 {
    url::Url::parse(relay.auth_base())
        .ok()
        .and_then(|u| u.port_or_known_default())
        .unwrap_or(if relay.is_secure() { 443 } else { 80 })
}

/// The one check before every WebSocket connect, POST and GET. Looks the name up (an IP
/// literal is not looked up), within `limit`.
pub fn check_target<'a>(
    resolver: &Arc<dyn Resolve>,
    target: impl Into<Target<'a>>,
    policy: &Policy,
    limit: Duration,
) -> Result<Checked, CheckError> {
    let Target { host, port, secure } = target.into();
    if policy.own_ports.contains(&port) {
        return Err(CheckError::Refused(Refusal::OwnPort));
    }
    let literal = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host)
        .parse::<IpAddr>()
        .ok();
    let ips = match literal {
        Some(ip) => vec![ip],
        None => lookup_within(resolver, host, port, limit)?,
    };
    if ips.is_empty() {
        return Err(CheckError::Lookup);
    }
    let mut needs = Confirmed::default();
    for ip in &ips {
        let class = classify(*ip).map_err(CheckError::Refused)?;
        if policy.strict && !(secure && class == AddrClass::Public && is_plain_public(*ip)) {
            return Err(CheckError::Refused(Refusal::NotPublic));
        }
        if !secure && class != AddrClass::Loopback {
            return Err(CheckError::Refused(Refusal::Insecure));
        }
        if !policy.confirmed.allows(class) {
            needs.add(class);
        }
    }
    if needs != Confirmed::default() {
        return Err(CheckError::NotConfirmed(needs));
    }
    let mut addrs: Vec<SocketAddr> = Vec::new();
    for ip in ips {
        let a = SocketAddr::new(ip, port);
        if !addrs.contains(&a) && addrs.len() < MAX_ADDRS {
            addrs.push(a);
        }
    }
    Ok(Checked { addrs })
}

/// The lookup on its own thread, given up after `limit` (the thread is left to finish).
fn lookup_within(
    resolver: &Arc<dyn Resolve>,
    host: &str,
    port: u16,
    limit: Duration,
) -> Result<Vec<IpAddr>, CheckError> {
    let (tx, rx) = mpsc::channel();
    let r = Arc::clone(resolver);
    let h = host.to_string();
    std::thread::Builder::new()
        .name("plugin-net-lookup".into())
        .spawn(move || {
            let _ = tx.send(r.lookup(&h, port));
        })
        .map_err(|_| CheckError::Lookup)?;
    match rx.recv_timeout(limit) {
        Ok(Ok(ips)) => Ok(ips),
        _ => Err(CheckError::Lookup),
    }
}

/// Sort one address. An IPv4-mapped (`::ffff:0:0/96`) or translated (`64:ff9b::/96`) IPv6
/// address is sorted by the IPv4 address inside it.
pub fn classify(ip: IpAddr) -> Result<AddrClass, Refusal> {
    match ip {
        IpAddr::V4(v4) => classify_v4(v4),
        IpAddr::V6(v6) => classify_v6(v6),
    }
}

/// For an address [`classify`] calls public: does it stand for itself? Not when it is an IPv6
/// address that wraps an IPv4 one (mapped, translated, 6to4 `2002::/16`, Teredo `2001::/32`)
/// or lies outside `2000::/3`, the only part of IPv6 given out.
fn is_plain_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(_) => true,
        IpAddr::V6(v6) => {
            let s = v6.segments();
            (s[0] & 0xe000) == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && s[1] == 0)
        }
    }
}

fn classify_v4(ip: Ipv4Addr) -> Result<AddrClass, Refusal> {
    let [a, b, c, _] = ip.octets();
    if a == 0 {
        // 0.0.0.0/8, "this network": 0.0.0.0 itself and what some systems treat as it.
        return Err(Refusal::Unspecified);
    }
    if ip.is_multicast() {
        return Err(Refusal::Multicast);
    }
    if a >= 240 {
        // 240.0.0.0/4 and the broadcast address.
        return Err(Refusal::Reserved);
    }
    if ip.is_loopback() {
        return Ok(AddrClass::Loopback);
    }
    let local = ip.is_private()
        || ip.is_link_local()
        // Shared address space (carrier-grade NAT), 100.64.0.0/10.
        || (a == 100 && (64..128).contains(&b))
        // IETF protocol assignments, 192.0.0.0/24.
        || (a == 192 && b == 0 && c == 0)
        // Benchmarking, 198.18.0.0/15.
        || (a == 198 && (b == 18 || b == 19));
    Ok(if local {
        AddrClass::Private
    } else {
        AddrClass::Public
    })
}

fn classify_v6(ip: Ipv6Addr) -> Result<AddrClass, Refusal> {
    let s = ip.segments();
    // IPv4-mapped, ::ffff:0:0/96.
    if let Some(v4) = ip.to_ipv4_mapped() {
        return classify_v4(v4);
    }
    // IPv4/IPv6 translation, 64:ff9b::/96 (RFC 6052).
    if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return classify_v4(embedded_v4(s));
    }
    if ip.is_unspecified() {
        return Err(Refusal::Unspecified);
    }
    if ip.is_loopback() {
        return Ok(AddrClass::Loopback);
    }
    if ip.is_multicast() {
        return Err(Refusal::Multicast);
    }
    // The deprecated IPv4-compatible ::/96 and the SIIT ::ffff:0:0:0/96: never a relay.
    if s[..6] == [0; 6] || s[..6] == [0, 0, 0, 0, 0xffff, 0] {
        return Err(Refusal::Reserved);
    }
    let local = (s[0] & 0xfe00) == 0xfc00 // unique local, fc00::/7
        || (s[0] & 0xffc0) == 0xfe80 // link-local, fe80::/10
        || (s[0] & 0xffc0) == 0xfec0 // site-local (deprecated), fec0::/10
        || (s[0] == 0x64 && s[1] == 0xff9b && s[2] == 1); // local-use translation, 64:ff9b:1::/48
    Ok(if local {
        AddrClass::Private
    } else {
        AddrClass::Public
    })
}

fn embedded_v4(s: [u16; 8]) -> Ipv4Addr {
    let [a, b] = s[6].to_be_bytes();
    let [c, d] = s[7].to_be_bytes();
    Ipv4Addr::new(a, b, c, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn address_classes_for_both_families() {
        use AddrClass::*;
        use Refusal::*;
        let table: &[(&str, Result<AddrClass, Refusal>)] = &[
            // IPv4
            ("203.0.113.7", Ok(Public)),
            ("198.51.100.20", Ok(Public)),
            ("127.0.0.1", Ok(Loopback)),
            ("127.255.255.254", Ok(Loopback)),
            ("10.0.0.1", Ok(Private)),
            ("172.16.0.1", Ok(Private)),
            ("172.31.255.255", Ok(Private)),
            ("172.32.0.1", Ok(Public)),
            ("192.168.1.10", Ok(Private)),
            ("169.254.10.20", Ok(Private)),
            ("100.64.0.1", Ok(Private)),
            ("100.127.255.255", Ok(Private)),
            ("100.128.0.1", Ok(Public)),
            ("192.0.0.8", Ok(Private)),
            ("198.18.0.1", Ok(Private)),
            ("0.0.0.0", Err(Unspecified)),
            ("0.1.2.3", Err(Unspecified)),
            ("224.0.0.1", Err(Multicast)),
            ("239.255.255.250", Err(Multicast)),
            ("240.0.0.1", Err(Reserved)),
            ("255.255.255.255", Err(Reserved)),
            // IPv6
            ("2001:db8::1", Ok(Public)),
            ("2606:4700::1111", Ok(Public)),
            ("::1", Ok(Loopback)),
            ("fc00::1", Ok(Private)),
            ("fd12:3456::1", Ok(Private)),
            ("fe80::1", Ok(Private)),
            ("febf::1", Ok(Private)),
            ("fec0::1", Ok(Private)),
            ("64:ff9b:1::a00:1", Ok(Private)),
            ("::", Err(Unspecified)),
            ("ff02::1", Err(Multicast)),
            ("ff0e::1", Err(Multicast)),
            ("::7f00:1", Err(Reserved)),
            ("::ffff:0:7f00:1", Err(Reserved)),
            // IPv4-mapped, ::ffff:0:0/96: by the IPv4 inside.
            ("::ffff:127.0.0.1", Ok(Loopback)),
            ("::ffff:10.1.2.3", Ok(Private)),
            ("::ffff:192.168.0.1", Ok(Private)),
            ("::ffff:169.254.0.1", Ok(Private)),
            ("::ffff:203.0.113.7", Ok(Public)),
            ("::ffff:0.0.0.0", Err(Unspecified)),
            ("::ffff:224.0.0.1", Err(Multicast)),
            // Translated, 64:ff9b::/96: by the IPv4 inside.
            ("64:ff9b::127.0.0.1", Ok(Loopback)),
            ("64:ff9b::10.0.0.1", Ok(Private)),
            ("64:ff9b::169.254.1.1", Ok(Private)),
            ("64:ff9b::203.0.113.7", Ok(Public)),
            ("64:ff9b::0.0.0.0", Err(Unspecified)),
            ("64:ff9b::239.1.1.1", Err(Multicast)),
        ];
        for (ip, want) in table {
            let got = classify(ip.parse().unwrap());
            assert_eq!(got, *want, "{ip}");
        }
    }

    /// A resolver that answers from a queue, then repeats its last answer.
    struct Stub(Mutex<(Vec<Vec<IpAddr>>, Vec<IpAddr>)>);

    impl Stub {
        fn answering(answers: &[&[&str]]) -> Arc<dyn Resolve> {
            let parse = |a: &[&str]| a.iter().map(|s| s.parse().unwrap()).collect::<Vec<_>>();
            Arc::new(Self(Mutex::new((
                answers.iter().rev().map(|a| parse(a)).collect(),
                Vec::new(),
            ))))
        }
    }

    impl Resolve for Stub {
        fn lookup(&self, _host: &str, _port: u16) -> std::io::Result<Vec<IpAddr>> {
            let mut g = self.0.lock().unwrap();
            if let Some(next) = g.0.pop() {
                g.1 = next;
            }
            Ok(g.1.clone())
        }
    }

    const LIMIT: Duration = Duration::from_secs(2);

    fn addr(s: &str) -> RelayAddress {
        RelayAddress::parse_setting(s).unwrap()
    }

    #[test]
    fn every_answer_is_sorted_and_the_strictest_wins() {
        let relay = addr("wss://relay.test");
        let public = Policy::default();
        // Public, then loopback for the same name: the second check refuses.
        let r = Stub::answering(&[&["203.0.113.7"], &["127.0.0.1"]]);
        let ok = check_target(&r, &relay, &public, LIMIT).unwrap();
        assert_eq!(ok.addrs(), &["203.0.113.7:443".parse().unwrap()]);
        assert_eq!(
            check_target(&r, &relay, &public, LIMIT),
            Err(CheckError::NotConfirmed(Confirmed {
                private: false,
                loopback: true
            }))
        );
        // One public and one private record: not public.
        let r = Stub::answering(&[&["203.0.113.7", "10.0.0.5"]]);
        assert_eq!(
            check_target(&r, &relay, &public, LIMIT),
            Err(CheckError::NotConfirmed(Confirmed {
                private: true,
                loopback: false
            }))
        );
        let both = Policy {
            confirmed: Confirmed {
                private: true,
                loopback: false,
            },
            ..Policy::default()
        };
        assert_eq!(
            check_target(&r, &relay, &both, LIMIT)
                .unwrap()
                .addrs()
                .len(),
            2
        );
        // A refused answer among good ones refuses the name, confirmed or not.
        let all = Policy {
            confirmed: Confirmed {
                private: true,
                loopback: true,
            },
            ..Policy::default()
        };
        for bad in ["0.0.0.0", "::", "224.0.0.1", "ff02::1", "::ffff:0.0.0.0"] {
            let r = Stub::answering(&[&["203.0.113.7", bad]]);
            assert!(
                matches!(
                    check_target(&r, &relay, &all, LIMIT),
                    Err(CheckError::Refused(_))
                ),
                "{bad}"
            );
        }
        // No answer at all.
        let r = Stub::answering(&[&[]]);
        assert_eq!(
            check_target(&r, &relay, &all, LIMIT),
            Err(CheckError::Lookup)
        );
    }

    #[test]
    fn mapped_and_translated_answers_need_the_confirm_of_their_ipv4() {
        let relay = addr("wss://relay.test:8443");
        for (answer, needs) in [
            (
                "::ffff:127.0.0.1",
                Confirmed {
                    private: false,
                    loopback: true,
                },
            ),
            (
                "64:ff9b::7f00:1",
                Confirmed {
                    private: false,
                    loopback: true,
                },
            ),
            (
                "::ffff:192.168.0.2",
                Confirmed {
                    private: true,
                    loopback: false,
                },
            ),
            (
                "64:ff9b::a00:1",
                Confirmed {
                    private: true,
                    loopback: false,
                },
            ),
        ] {
            let r = Stub::answering(&[&[answer]]);
            assert_eq!(
                check_target(&r, &relay, &Policy::default(), LIMIT),
                Err(CheckError::NotConfirmed(needs)),
                "{answer}"
            );
        }
    }

    #[test]
    fn literals_are_not_looked_up_and_ports_are_compared() {
        // A resolver that would say public: a literal never asks it.
        let r = Stub::answering(&[&["203.0.113.7"]]);
        for lit in [
            "wss://127.0.0.1:9000",
            "wss://[::1]:9000",
            "ws://127.0.0.1:9000",
        ] {
            assert_eq!(
                check_target(&r, &addr(lit), &Policy::default(), LIMIT),
                Err(CheckError::NotConfirmed(Confirmed {
                    private: false,
                    loopback: true
                })),
                "{lit}"
            );
        }
        let lo = Policy {
            confirmed: Confirmed {
                private: false,
                loopback: true,
            },
            own_ports: vec![9000],
            ..Policy::default()
        };
        assert_eq!(
            check_target(&r, &addr("wss://[::1]:9000"), &lo, LIMIT),
            Err(CheckError::Refused(Refusal::OwnPort))
        );
        // The default port counts as well.
        let p443 = Policy {
            own_ports: vec![443],
            ..Policy::default()
        };
        assert_eq!(
            check_target(&r, &addr("wss://relay.test"), &p443, LIMIT),
            Err(CheckError::Refused(Refusal::OwnPort))
        );
        assert_eq!(port_of(&addr("ws://localhost")), 80);
        assert_eq!(port_of(&addr("wss://relay.test")), 443);
        assert_eq!(port_of(&addr("https://relay.test:8443")), 8443);
    }

    #[test]
    fn plain_text_goes_to_this_computer_only() {
        // `ws://localhost` whose name resolves elsewhere: refused, confirmed or not.
        let all = Policy {
            confirmed: Confirmed {
                private: true,
                loopback: true,
            },
            ..Policy::default()
        };
        for answer in ["192.168.1.2", "203.0.113.7", "::ffff:10.0.0.1"] {
            let r = Stub::answering(&[&["127.0.0.1", answer]]);
            assert_eq!(
                check_target(&r, &addr("ws://localhost:8080"), &all, LIMIT),
                Err(CheckError::Refused(Refusal::Insecure)),
                "{answer}"
            );
        }
        let r = Stub::answering(&[&["127.0.0.1", "::1"]]);
        assert_eq!(
            check_target(&r, &addr("ws://localhost:8080"), &all, LIMIT)
                .unwrap()
                .addrs()
                .len(),
            2
        );
    }

    #[test]
    fn a_lookup_that_hangs_is_given_up() {
        struct Slow;
        impl Resolve for Slow {
            fn lookup(&self, _: &str, _: u16) -> std::io::Result<Vec<IpAddr>> {
                std::thread::sleep(Duration::from_secs(3));
                Ok(vec!["203.0.113.7".parse().unwrap()])
            }
        }
        let r: Arc<dyn Resolve> = Arc::new(Slow);
        let t0 = std::time::Instant::now();
        assert_eq!(
            check_target(
                &r,
                &addr("wss://relay.test"),
                &Policy::default(),
                Duration::from_millis(200)
            ),
            Err(CheckError::Lookup)
        );
        assert!(t0.elapsed() < Duration::from_secs(2));
    }
}

//! The Host and Origin guard: only this server's own IP literal and port get an answer.
//!
//! `Host` must be exactly `<bind ip>:<port>`: no name is accepted, so a page that points its
//! own name at this address (DNS rebinding) is refused. `Origin`, when sent, must be
//! `http://<bind ip>:<port>`; every `POST` must send it (browsers always do on a POST, so a
//! missing one is not a browser on the paired page). `Sec-Fetch-Site`, when sent, must be
//! `same-origin` or `none`.

use std::net::IpAddr;

/// The request headers the guard looks at (each `None` when not sent).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Seen<'a> {
    pub(crate) method: &'a str,
    pub(crate) host: Option<&'a str>,
    pub(crate) origin: Option<&'a str>,
    pub(crate) fetch_site: Option<&'a str>,
}

pub(crate) fn check(bind: IpAddr, port: u16, seen: Seen<'_>) -> Result<(), &'static str> {
    let own = authority(bind, port);
    let Some(host) = seen.host else {
        return Err("the request has no Host header");
    };
    if host != own {
        return Err("Host must be this server's address and port");
    }
    match seen.origin {
        Some(o) => {
            let ok = o
                .get(..7)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://"))
                && o[7..] == own;
            if !ok {
                return Err("Origin must be this server's own page");
            }
        }
        None if seen.method == "POST" => return Err("a POST must carry Origin"),
        None => {}
    }
    if let Some(site) = seen.fetch_site
        && !["same-origin", "none"]
            .iter()
            .any(|ok| site.eq_ignore_ascii_case(ok))
    {
        return Err("requests from web pages on other sites are refused");
    }
    Ok(())
}

/// `ip:port` as a browser writes it in `Host` for an IPv4 literal.
pub(crate) fn authority(bind: IpAddr, port: u16) -> String {
    format!("{bind}:{port}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    const IP: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));

    fn seen<'a>(
        method: &'a str,
        host: Option<&'a str>,
        origin: Option<&'a str>,
        site: Option<&'a str>,
    ) -> Seen<'a> {
        Seen {
            method,
            host,
            origin,
            fetch_site: site,
        }
    }

    #[test]
    fn host_must_be_the_exact_ip_literal_and_port() {
        assert!(check(IP, 8766, seen("GET", Some("192.168.1.20:8766"), None, None)).is_ok());
        for bad in [
            "localhost:8766",
            "pc.local:8766",
            "192.168.1.20",
            "192.168.1.20:8765",
            "192.168.1.21:8766",
            "evil.example:8766",
            "192.168.001.020:8766",
            "",
        ] {
            assert!(
                check(IP, 8766, seen("GET", Some(bad), None, None)).is_err(),
                "{bad}"
            );
        }
        assert!(check(IP, 8766, seen("GET", None, None, None)).is_err());
    }

    #[test]
    fn origin_rules() {
        let host = Some("192.168.1.20:8766");
        assert!(
            check(
                IP,
                8766,
                seen("POST", host, Some("http://192.168.1.20:8766"), None)
            )
            .is_ok()
        );
        assert!(
            check(IP, 8766, seen("POST", host, None, None)).is_err(),
            "POST needs Origin"
        );
        for bad in [
            "https://192.168.1.20:8766",
            "http://192.168.1.20:8765",
            "http://evil.example",
            "null",
        ] {
            assert!(
                check(IP, 8766, seen("GET", host, Some(bad), None)).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn cross_site_fetch_metadata_is_refused() {
        let host = Some("192.168.1.20:8766");
        assert!(check(IP, 8766, seen("GET", host, None, Some("same-origin"))).is_ok());
        assert!(check(IP, 8766, seen("GET", host, None, Some("none"))).is_ok());
        assert!(check(IP, 8766, seen("GET", host, None, Some("cross-site"))).is_err());
        assert!(check(IP, 8766, seen("GET", host, None, Some("same-site"))).is_err());
    }
}

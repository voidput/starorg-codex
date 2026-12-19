//! The Host and Origin guard: only this server's own names get an answer.
//!
//! `Host` must be exactly `127.0.0.1:<port>` or `localhost:<port>` (letter case ignored). A
//! page on another site that points its own name at 127.0.0.1 (DNS rebinding) sends its own
//! name in `Host`, so it is refused. `Origin` is optional (the two bridge clients are not
//! browsers and send none); when sent it must be `http://` plus one of the same two names.
//!
//! `Sec-Fetch-Site`, when sent, must be `same-origin` or `none`. Browsers send no `Origin` on
//! a cross-site `<img>`, `<script>` or link load, but every current browser sends this header,
//! so a web page cannot make the bridge run a route at all. The two clients send none.

const NAMES: [&str; 2] = ["127.0.0.1", "localhost"];

/// The request headers the guard looks at (each `None` when not sent).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Seen<'a> {
    pub(crate) host: Option<&'a str>,
    pub(crate) origin: Option<&'a str>,
    pub(crate) fetch_site: Option<&'a str>,
}

pub(crate) fn check(port: u16, seen: Seen<'_>) -> Result<(), String> {
    let Seen {
        host,
        origin,
        fetch_site,
    } = seen;
    let Some(host) = host else {
        return Err("the request has no Host header".into());
    };
    if !own(host, port) {
        return Err(format!("Host must be 127.0.0.1:{port} or localhost:{port}"));
    }
    if let Some(o) = origin {
        let ok = o
            .get(..7)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://"))
            && own(&o[7..], port);
        if !ok {
            return Err(format!(
                "Origin must be http://127.0.0.1:{port} or http://localhost:{port}"
            ));
        }
    }
    if let Some(site) = fetch_site
        && !["same-origin", "none"]
            .iter()
            .any(|ok| site.eq_ignore_ascii_case(ok))
    {
        return Err("requests from web pages on other sites are refused".into());
    }
    Ok(())
}

fn own(authority: &str, port: u16) -> bool {
    let want = port.to_string();
    authority
        .rsplit_once(':')
        .is_some_and(|(name, p)| p == want && NAMES.iter().any(|n| name.eq_ignore_ascii_case(n)))
}

//! The loopback redirect listener (RFC 8252 §7.3): `127.0.0.1` on a free port, path
//! `/callback`, one answer. The server sends the browser back here with `?code=&state=` (or
//! `?error=access_denied&state=` when the user cancels on Discord).

use super::StarOrgError;
use super::pkce;
use super::wire;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::time::{Duration, Instant};

const PAGE_OK: &str = "<!doctype html><meta charset=utf-8><title>StarOrg Codex</title><body style=\"font:16px system-ui;margin:3rem\"><h1>Signed in</h1><p>You can close this tab and go back to StarOrg Codex.</p>";
const PAGE_CANCELLED: &str = "<!doctype html><meta charset=utf-8><title>StarOrg Codex</title><body style=\"font:16px system-ui;margin:3rem\"><h1>Sign-in cancelled</h1><p>Nothing was linked. You can close this tab.</p>";
const PAGE_BAD: &str = "<!doctype html><meta charset=utf-8><title>StarOrg Codex</title><body style=\"font:16px system-ui;margin:3rem\"><h1>This sign-in was not started by StarOrg Codex</h1><p>Nothing was linked. Start again from the app.</p>";

/// Longest time one request may take to arrive (a browser sends it at once).
const REQUEST_TIME: Duration = Duration::from_secs(5);

pub struct Loopback {
    listener: TcpListener,
    port: u16,
}

impl Loopback {
    /// Bind `127.0.0.1:0` (an ephemeral port picked by the OS).
    pub fn bind() -> Result<Self, StarOrgError> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .map_err(|e| StarOrgError::Network(format!("cannot listen on 127.0.0.1: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| StarOrgError::Network(e.to_string()))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|e| StarOrgError::Network(e.to_string()))?;
        Ok(Self { listener, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.listener.local_addr().ok()
    }

    /// `http://127.0.0.1:<port>/callback`, the only form the server accepts besides `[::1]`.
    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}/callback", self.port)
    }

    /// Wait for the browser's return until `deadline` or `cancel()`. Other paths get a 404
    /// and a `/callback` with a `state` that is not ours gets an error page; the wait goes on
    /// after both, so another program on this computer cannot end the attempt. Each request
    /// must arrive whole within [`REQUEST_TIME`] (and by `deadline`), so a slow peer cannot
    /// hold off Cancel.
    pub fn wait(
        &self,
        expected_state: &str,
        deadline: Instant,
        cancel: &dyn Fn() -> bool,
    ) -> Result<String, StarOrgError> {
        loop {
            if cancel() {
                return Err(StarOrgError::Cancelled("sign-in cancelled".into()));
            }
            if Instant::now() >= deadline {
                return Err(StarOrgError::Timeout);
            }
            let (mut stream, peer) = match self.listener.accept() {
                Ok(x) => x,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(40));
                    continue;
                }
                Err(e) => return Err(StarOrgError::Network(e.to_string())),
            };
            if !peer.ip().is_loopback() {
                continue;
            }
            let _ = stream.set_nonblocking(false);
            let by = deadline.min(Instant::now() + REQUEST_TIME);
            let Some(req) = wire::read_request(&mut stream, by) else {
                wire::respond(&mut stream, 400, "text/plain", &[], b"bad request");
                continue;
            };
            if req.method != "GET" || req.path != "/callback" {
                wire::respond(&mut stream, 404, "text/plain", &[], b"not found");
                continue;
            }
            let state_ok = req
                .param("state")
                .is_some_and(|s| pkce::same(s, expected_state));
            if !state_ok {
                wire::respond(
                    &mut stream,
                    400,
                    "text/html; charset=utf-8",
                    &[],
                    PAGE_BAD.as_bytes(),
                );
                continue;
            }
            if let Some(e) = req.param("error") {
                wire::respond(
                    &mut stream,
                    200,
                    "text/html; charset=utf-8",
                    &[],
                    PAGE_CANCELLED.as_bytes(),
                );
                return Err(StarOrgError::Cancelled(if e == "access_denied" {
                    "sign-in cancelled on Discord".into()
                } else {
                    "StarOrg Tools could not finish the sign-in".into()
                }));
            }
            match req.param("code").filter(|c| (16..=128).contains(&c.len())) {
                Some(code) => {
                    wire::respond(
                        &mut stream,
                        200,
                        "text/html; charset=utf-8",
                        &[],
                        PAGE_OK.as_bytes(),
                    );
                    return Ok(code.to_string());
                }
                None => {
                    wire::respond(
                        &mut stream,
                        400,
                        "text/html; charset=utf-8",
                        &[],
                        PAGE_BAD.as_bytes(),
                    );
                    return Err(StarOrgError::Protocol("callback without a code".into()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn get(port: u16, target: &str) -> String {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    fn run(targets: Vec<String>) -> Result<String, StarOrgError> {
        let lb = Loopback::bind().unwrap();
        assert!(lb.local_addr().unwrap().ip().is_loopback());
        assert_eq!(
            pkce::loopback_redirect_port(&lb.redirect_uri()),
            Some(lb.port())
        );
        let port = lb.port();
        let t = std::thread::spawn(move || {
            for x in targets {
                get(port, &x);
            }
        });
        let r = lb.wait(
            "expected-state-0123456789",
            Instant::now() + Duration::from_secs(10),
            &|| false,
        );
        t.join().unwrap();
        r
    }

    #[test]
    fn returns_the_code_after_ignoring_other_paths() {
        let r = run(vec![
            "/favicon.ico".into(),
            "/callback/extra?code=x".into(),
            "/callback?code=one-time-code-abcdef&state=expected-state-0123456789".into(),
        ]);
        assert_eq!(r.unwrap(), "one-time-code-abcdef");
    }

    /// Like [`run`], with a short deadline; also returns each answer's status line.
    fn run_until(
        targets: Vec<String>,
        wait: Duration,
    ) -> (Result<String, StarOrgError>, Vec<String>) {
        let lb = Loopback::bind().unwrap();
        let port = lb.port();
        let t = std::thread::spawn(move || {
            targets
                .iter()
                .map(|x| get(port, x).lines().next().unwrap_or("").to_string())
                .collect::<Vec<_>>()
        });
        let r = lb.wait("expected-state-0123456789", Instant::now() + wait, &|| {
            false
        });
        (r, t.join().unwrap())
    }

    #[test]
    fn a_wrong_state_is_answered_and_the_wait_goes_on() {
        let (r, answers) = run_until(
            vec![
                "/callback?code=one-time-code-abcdef&state=someone-elses-state-xx".into(),
                "/callback?code=one-time-code-abcdef".into(),
            ],
            Duration::from_millis(1500),
        );
        assert!(matches!(r, Err(StarOrgError::Timeout)), "{r:?}");
        assert_eq!(answers, ["HTTP/1.1 400 Bad Request"; 2]);
    }

    #[test]
    fn a_right_callback_after_a_wrong_one_signs_in() {
        let r = run(vec![
            "/callback?code=someone-elses-code-xx&state=someone-elses-state-xx".into(),
            "/callback?code=one-time-code-abcdef&state=expected-state-0123456789".into(),
        ]);
        assert_eq!(r.unwrap(), "one-time-code-abcdef");
    }

    /// A peer that sends a byte now and then does not hold the wait past the request time
    /// limit: Cancel is seen soon after.
    #[test]
    fn a_slow_request_does_not_hold_off_cancel() {
        let lb = Loopback::bind().unwrap();
        let port = lb.port();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let sp = stop.clone();
        let drip = std::thread::spawn(move || {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            for b in b"GET /callback?state=x HTTP/1.1\r\n".iter().cycle() {
                if sp.load(std::sync::atomic::Ordering::Relaxed) || s.write_all(&[*b]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        let start = Instant::now();
        // Cancelled while the slow peer is being read.
        let cancel = || start.elapsed() > Duration::from_millis(300);
        let r = lb.wait("s", Instant::now() + Duration::from_secs(60), &cancel);
        let took = start.elapsed();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        drip.join().unwrap();
        assert!(matches!(r, Err(StarOrgError::Cancelled(_))), "{r:?}");
        assert!(took < REQUEST_TIME + Duration::from_secs(3), "{took:?}");
    }

    #[test]
    fn cancel_on_discord_and_timeout() {
        let r = run(vec![
            "/callback?error=access_denied&state=expected-state-0123456789".into(),
        ]);
        assert!(matches!(r, Err(StarOrgError::Cancelled(_))), "{r:?}");
        let lb = Loopback::bind().unwrap();
        let r = lb.wait("s", Instant::now() + Duration::from_millis(100), &|| false);
        assert!(matches!(r, Err(StarOrgError::Timeout)));
        let r = lb.wait("s", Instant::now() + Duration::from_secs(5), &|| true);
        assert!(matches!(r, Err(StarOrgError::Cancelled(_))));
    }
}

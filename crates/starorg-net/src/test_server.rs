//! A loopback HTTP server with fixed answers by path, for the transports' tests.

use crate::starorg::wire;
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One canned answer: status, extra headers, body.
pub type Answer = (u16, Vec<(String, String)>, Vec<u8>);

/// What was asked: the path and whether an `Authorization` header came with it.
pub type Seen = (String, bool);

pub struct Server {
    pub base: String,
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<AtomicBool>,
}

impl Server {
    /// Unknown paths get a 404 with `{}`.
    pub fn start(routes: BTreeMap<String, Answer>) -> Self {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (sn, sp) = (seen.clone(), stop.clone());
        std::thread::spawn(move || {
            while !sp.load(Ordering::Relaxed) {
                let Ok((mut s, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                let _ = s.set_nonblocking(false);
                let deadline = Instant::now() + Duration::from_secs(5);
                let Some(req) = wire::read_request(&mut s, deadline) else {
                    continue;
                };
                let auth = req.header("authorization").is_some();
                sn.lock().unwrap().push((req.path.clone(), auth));
                let (status, extra, body) =
                    routes
                        .get(&req.path)
                        .cloned()
                        .unwrap_or((404, Vec::new(), b"{}".to_vec()));
                let extra: Vec<(&str, &str)> = extra
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                wire::respond(&mut s, status, "application/json", &extra, &body);
            }
        });
        Self { base, seen, stop }
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn ok(body: impl Into<Vec<u8>>) -> Answer {
    (200, Vec::new(), body.into())
}

/// A redirect to `to`.
pub fn moved(status: u16, to: &str) -> Answer {
    (
        status,
        vec![("Location".to_string(), to.to_string())],
        Vec::new(),
    )
}

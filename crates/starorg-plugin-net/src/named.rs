//! Requests to the hosts a plugin names in its manifest (plugin sandbox spec 22.4.2): HTTPS on
//! port 443, `GET` or `POST`, to a granted host and under a granted path prefix.
//!
//! [`NamedService::begin`] decides everything before anything is connected and hands back a
//! [`Ticket`]; [`Ticket::send`] blocks. The address check is [`crate::check_target`]: public
//! answers only, and nothing a user could confirm. A redirect is an error, there is no proxy and
//! no cookie store, and the answer is capped.

use crate::http::{HttpAnswer, MAX_HTTP_ANSWER, PostFailure, agent, exchange_json, failure};
use crate::signin::{PendingExchange, named_origin};
use crate::target::{Checked, Resolve, Target, check_target};
use crate::{Window, lock};
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A request gives up after this long.
pub const NAMED_TIMEOUT: Duration = Duration::from_secs(20);
/// At most this many requests a minute, for one plugin.
pub const REQUESTS_PER_MINUTE: usize = 30;
/// Requests at the same time, for one plugin.
pub const IN_FLIGHT: usize = 4;
/// Requests at the same time, for all plugins.
pub const IN_FLIGHT_ALL: usize = 16;
/// The largest answer, in bytes.
pub const MAX_ANSWER: usize = 1 << 20;
/// The longest path with its query, in bytes.
pub const MAX_PATH: usize = 2048;
pub const MAX_AUTHORIZATION: usize = 4096;
/// The largest body, in bytes.
pub const MAX_BODY: usize = 64 * 1024;

/// Hosts that many accounts share, each with everything below it: a host name alone does not
/// say who receives a request there. A stub manifest may name one only with a path prefix.
pub const SHARED_HOSTS: &[&str] = &[
    // Chat and webhooks
    "discord.com",
    "discordapp.com",
    "guilded.gg",
    "hooks.zapier.com",
    "ifttt.com",
    "logic.azure.com",
    "matrix.org",
    "office.com",
    "pipedream.net",
    "slack.com",
    "telegram.org",
    "webhook.site",
    // Code hosts, pastes and documents
    "airtable.com",
    "bitbucket.org",
    "codeberg.org",
    "codeberg.page",
    "gist.github.com",
    "github.com",
    "github.io",
    "githubusercontent.com",
    "gitlab.com",
    "gitlab.io",
    "google.com",
    "huggingface.co",
    "notion.com",
    "pastebin.com",
    "sourceforge.net",
    // Storage buckets
    "amazonaws.com",
    "backblazeb2.com",
    "cloudflarestorage.com",
    "digitaloceanspaces.com",
    "dropboxapi.com",
    "dropboxusercontent.com",
    "googleapis.com",
    "r2.dev",
    "wasabisys.com",
    "windows.net",
    // Workers, functions, pages and tunnels
    "azureedge.net",
    "azurewebsites.net",
    "cloudfront.net",
    "cloudfunctions.net",
    "deno.dev",
    "firebaseapp.com",
    "firebaseio.com",
    "fly.dev",
    "glitch.me",
    "herokuapp.com",
    "hf.space",
    "netlify.app",
    "ngrok-free.app",
    "ngrok.app",
    "ngrok.io",
    "on.aws",
    "ondigitalocean.app",
    "onrender.com",
    "pages.dev",
    "railway.app",
    "replit.app",
    "replit.dev",
    "run.app",
    "supabase.co",
    "surge.sh",
    "trycloudflare.com",
    "vercel.app",
    "web.app",
    "workers.dev",
];

/// Is `host` one of [`SHARED_HOSTS`] or below one?
pub fn is_shared_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    SHARED_HOSTS.iter().any(|s| {
        host.strip_suffix(s)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}

/// One granted `net` entry: a host, or a host and the start of every path on it.
/// `Debug` leaves the host out: it can be the address a user entered.
#[derive(Clone, PartialEq, Eq)]
pub struct NamedHost {
    pub host: String,
    /// Starts and ends with `/`.
    pub prefix: Option<String>,
}

impl fmt::Debug for NamedHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NamedHost").finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyType {
    Json,
    Text,
    /// Only the host's own: the exchange of a sign-in.
    Form,
}

impl BodyType {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Json => "application/json",
            Self::Text => "text/plain",
            Self::Form => "application/x-www-form-urlencoded",
        }
    }
}

/// What a plugin asks for. Nothing else can be expressed: no scheme, port or other header.
#[derive(Clone, PartialEq, Eq)]
pub struct NamedRequest {
    pub host: String,
    pub method: Method,
    /// With its query.
    pub path: String,
    pub body_type: Option<BodyType>,
    pub authorization: Option<String>,
    /// Only with [`Method::Post`].
    pub body: Option<String>,
}

impl fmt::Debug for NamedRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NamedRequest")
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}

const USER_AGENT: &str = concat!("starorg-codex/", env!("CARGO_PKG_VERSION"));

impl NamedRequest {
    /// The headers this request goes out with, beside `Content-Length`.
    fn headers(&self) -> impl Iterator<Item = (&'static str, &str)> {
        let body_type = self.body.as_ref().map(|_| {
            let t = self.body_type.unwrap_or(BodyType::Text);
            ("content-type", t.as_str())
        });
        [("accept", "*/*"), ("user-agent", USER_AGENT)]
            .into_iter()
            .chain(body_type)
            .chain(self.authorization.as_deref().map(|a| ("authorization", a)))
    }

    /// The bytes written for it after TLS: request line, headers, body.
    pub fn wire_len(&self) -> u64 {
        let line = |name: &str, value: usize| name.len() + ": ".len() + value + "\r\n".len();
        let method = match self.method {
            Method::Get => "GET",
            Method::Post => "POST",
        };
        let mut n = method.len() + " ".len() + self.path.len() + " HTTP/1.1\r\n".len();
        n += line("host", self.host.len());
        n += self.headers().map(|(k, v)| line(k, v.len())).sum::<usize>();
        if self.method == Method::Post {
            let len = self.body.as_ref().map_or(0, String::len);
            n += line("content-length", len.to_string().len()) + len;
        }
        (n + "\r\n".len()) as u64
    }

    /// Is its shape right, and is it to a granted host under a granted prefix?
    pub fn is_allowed(&self, granted: &[NamedHost]) -> bool {
        is_granted(granted, &self.host, &self.path)
            && self.authorization.as_ref().is_none_or(|a| {
                (1..=MAX_AUTHORIZATION).contains(&a.len())
                    && a.bytes().all(|b| (0x20..0x7f).contains(&b))
            })
            && self.body.as_ref().map_or(self.body_type.is_none(), |b| {
                self.method == Method::Post && b.len() <= MAX_BODY
            })
    }
}

/// Is `path` on `host` plain, and under one of `granted`?
pub fn is_granted(granted: &[NamedHost], host: &str, path: &str) -> bool {
    let entry = |g: &NamedHost| {
        g.host == host
            && g.prefix
                .as_ref()
                .is_none_or(|p| path.starts_with(p.as_str()))
    };
    granted.iter().any(entry) && is_plain_path(path)
}

/// A path that means the same to every server: no step up or down, no empty part, and no such
/// thing written in a way some server undoes. So it cannot leave the prefix it starts with.
fn is_plain_path(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    path.len() <= MAX_PATH
        && path.starts_with('/')
        && path.bytes().all(|b| (0x21..0x7f).contains(&b))
        && ![
            "//", "\\", "#", "%2e", "%2f", "%5c", "%252e", "%252f", "%255c",
        ]
        .iter()
        .any(|bad| low.contains(bad))
        && !path.split(['/', '?']).any(|part| {
            // `..;x` is `..` to some servers.
            matches!(part.split(';').next(), Some("." | ".."))
        })
}

/// The requests of all plugins that are under way.
#[derive(Debug, Default)]
pub struct InFlight(AtomicUsize);

/// One of them.
#[derive(Debug)]
struct Slot(Arc<InFlight>);

impl InFlight {
    fn take(self: &Arc<Self>, max: usize) -> Option<Slot> {
        // Given back by the drop when it was one too many.
        let slot = Slot(self.clone());
        (self.0.fetch_add(1, Ordering::AcqRel) < max).then_some(slot)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The requests of one plugin. Its rate counts on across a stop and a start when the caller
/// keeps the service.
pub struct NamedService {
    resolver: Arc<dyn Resolve>,
    rate: Mutex<Window>,
    own: Arc<InFlight>,
    all: Arc<InFlight>,
    /// Tests: connect here over plain HTTP, after every check.
    #[cfg(test)]
    instead: Option<std::net::SocketAddr>,
}

impl fmt::Debug for NamedService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NamedService { .. }")
    }
}

/// A request that may go out. It counts as under way until it is dropped.
pub struct Ticket {
    request: NamedRequest,
    /// The largest answer it takes, in bytes.
    most: usize,
    resolver: Arc<dyn Resolve>,
    _slots: [Slot; 2],
    #[cfg(test)]
    instead: Option<std::net::SocketAddr>,
}

impl fmt::Debug for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Ticket").field(&self.request).finish()
    }
}

impl NamedService {
    /// `all`: one for the whole app.
    pub fn new(resolver: Arc<dyn Resolve>, all: Arc<InFlight>) -> Self {
        Self {
            resolver,
            rate: Mutex::new(Window::new(REQUESTS_PER_MINUTE, Duration::from_secs(60))),
            own: Arc::default(),
            all,
            #[cfg(test)]
            instead: None,
        }
    }

    /// May `request` go out now? `granted`: the `net` grants that are on. Never waits.
    pub fn begin(
        &self,
        request: NamedRequest,
        granted: &[NamedHost],
        now: Instant,
    ) -> Result<Ticket, PostFailure> {
        // Asking counts, refused or not.
        lock(&self.rate)
            .take(now)
            .map_err(|_| PostFailure::RateLimited)?;
        if !request.is_allowed(granted) {
            return Err(PostFailure::Refused);
        }
        let own = self.own.take(IN_FLIGHT).ok_or(PostFailure::RateLimited)?;
        let all = self
            .all
            .take(IN_FLIGHT_ALL)
            .ok_or(PostFailure::RateLimited)?;
        Ok(Ticket {
            request,
            most: MAX_ANSWER,
            resolver: self.resolver.clone(),
            _slots: [own, all],
            #[cfg(test)]
            instead: self.instead,
        })
    }

    /// The one exchange of `sign_in` at `to`, with the code the host kept. Refused, and the
    /// sign-in used up, for another host than the one it was started with or a `verifier` its
    /// challenge was not made of. The same checks and limits as [`Self::begin`].
    pub fn begin_exchange(
        &self,
        sign_in: PendingExchange,
        verifier: &str,
        to: ExchangeAt<'_>,
        granted: &[NamedHost],
        now: Instant,
    ) -> Result<Ticket, PostFailure> {
        let code = sign_in
            .open(&named_origin(to.host), verifier)
            .ok_or(PostFailure::Refused)?;
        let (body_type, body) = if to.form {
            let mut form = url::form_urlencoded::Serializer::new(String::new());
            form.append_pair("code", code.expose_secret());
            form.append_pair("verifier", verifier);
            (BodyType::Form, form.finish())
        } else {
            (BodyType::Json, exchange_json(&code, verifier))
        };
        let request = NamedRequest {
            host: to.host.into(),
            method: Method::Post,
            path: to.path.into(),
            body_type: Some(body_type),
            authorization: None,
            body: Some(body),
        };
        let ticket = self.begin(request, granted, now)?;
        Ok(Ticket {
            most: MAX_HTTP_ANSWER,
            ..ticket
        })
    }
}

/// Where a sign-in at a named host trades its code. No `Debug`, as the host can be the user's.
#[derive(Clone, Copy)]
pub struct ExchangeAt<'a> {
    pub host: &'a str,
    pub path: &'a str,
    /// As a form; else as JSON.
    pub form: bool,
}

impl Ticket {
    /// [`NamedRequest::wire_len`].
    pub fn wire_len(&self) -> u64 {
        self.request.wire_len()
    }

    /// What goes out. For tests of the app; an exchange has the code in its body.
    pub fn request(&self) -> &NamedRequest {
        &self.request
    }

    /// Checks the address and sends. Blocking, up to [`NAMED_TIMEOUT`].
    /// [`PostFailure::Address`]: nothing was connected, so nothing was sent.
    pub fn send(self) -> Result<HttpAnswer, PostFailure> {
        let until = Instant::now() + NAMED_TIMEOUT;
        let r = &self.request;
        let target = Target {
            host: &r.host,
            port: 443,
            secure: true,
        };
        let checked =
            check_target(&self.resolver, target, NAMED_TIMEOUT).map_err(PostFailure::Address)?;
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(PostFailure::Timeout);
        }
        let (scheme, checked) = self.route(checked);
        let agent = agent(scheme == "https", &checked, left);
        let url = format!("{scheme}://{}{}", r.host, r.path);
        let sent = match r.method {
            Method::Get => {
                let mut req = agent.get(url);
                for (name, value) in r.headers() {
                    req = req.header(name, value);
                }
                req.call()
            }
            Method::Post => {
                let mut req = agent.post(url);
                for (name, value) in r.headers() {
                    req = req.header(name, value);
                }
                req.send(r.body.as_deref().unwrap_or_default().as_bytes())
            }
        };
        let mut answer = sent.map_err(|e| failure(&e))?;
        let status = answer.status().as_u16();
        if (300..400).contains(&status) {
            return Err(PostFailure::Redirect);
        }
        let bytes = answer
            .body_mut()
            .with_config()
            .limit(self.most as u64)
            .read_to_vec()
            .map_err(|e| failure(&e))?;
        let body = String::from_utf8_lossy(&bytes).into_owned();
        // Replaced bytes can make it longer.
        if body.len() > self.most {
            return Err(PostFailure::TooBig);
        }
        Ok(HttpAnswer { status, body })
    }

    #[cfg(not(test))]
    fn route(&self, checked: Checked) -> (&'static str, Checked) {
        ("https", checked)
    }

    #[cfg(test)]
    fn route(&self, checked: Checked) -> (&'static str, Checked) {
        match self.instead {
            Some(to) => ("http", Checked::only(to)),
            None => ("https", checked),
        }
    }
}

#[cfg(test)]
mod tests;

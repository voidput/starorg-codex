//! `net_request`: requests to the hosts a plugin's grants name (spec 22.4.2). The checks, the
//! limits and the connection are `starorg_plugin_net::named`; here are the mapping to the
//! interface, the count of the day and a thread for each request.

use std::sync::Arc;

use starorg_plugin_api::wasm::{Action, ContentType, EventKind, HttpFailClass, HttpMethod, Opaque};
use starorg_plugin_host::sandbox::{Cx, Granted, Outcome, Service, StopCause};
use starorg_plugin_net::named::{BodyType, Method, NamedHost, NamedRequest, NamedService, Ticket};
use starorg_plugin_net::{CheckError, HttpAnswer, PostFailure, ServerAddress};

use super::server::{counted, told, way};
use super::usage::{Usage, today};

/// Sends one request. Blocking.
type Send = fn(Ticket) -> Result<HttpAnswer, PostFailure>;

pub struct NetService {
    named: Arc<NamedService>,
    usage: Arc<Usage>,
    sent_per_day: u64,
    /// The one the user entered.
    server: Option<ServerAddress>,
    send: Send,
}

impl NetService {
    pub fn new(named: Arc<NamedService>, usage: Arc<Usage>, sent_per_day: u64) -> NetService {
        NetService {
            named,
            usage,
            sent_per_day,
            server: None,
            send: Ticket::send,
        }
    }

    /// With the server the user entered, for a plugin that has `user_server`.
    pub fn with_server(self, server: Option<ServerAddress>) -> NetService {
        NetService { server, ..self }
    }

    /// With another way to send, for tests: none of them opens a connection.
    #[cfg(test)]
    pub fn sending(self, send: Send) -> NetService {
        NetService { send, ..self }
    }

    fn ask(&self, id: u32, request: NamedRequest, cx: &Cx<'_>) -> Result<(), PostFailure> {
        let wrote = request.host;
        let to = way(&wrote, cx.granted, self.server.as_ref());
        let hidden = to.hidden;
        let request = NamedRequest {
            host: to.host,
            ..request
        };
        let ticket = self.named.begin(request, &to.granted, cx.now)?;
        let (bytes, day) = (counted(&ticket, &wrote), today());
        if !self.usage.send(bytes, self.sent_per_day, day) {
            return Err(PostFailure::RateLimited);
        }
        let (events, usage, send) = (cx.events.clone(), self.usage.clone(), self.send);
        let started = std::thread::Builder::new()
            .name("plugin-net-request".into())
            .spawn(move || {
                let result = send(ticket);
                if matches!(result, Err(PostFailure::Address(_))) {
                    usage.unsent(bytes, day);
                }
                events.push(match told(result, hidden) {
                    Ok(a) => EventKind::Http {
                        id,
                        status: a.status,
                        body: Opaque(a.body),
                    },
                    Err(e) => failed(id, e),
                });
            });
        started.map(drop).map_err(|_| {
            self.usage.unsent(bytes, day);
            PostFailure::Network
        })
    }
}

/// The `net` grants that are on.
pub(super) fn hosts(granted: &Granted) -> Vec<NamedHost> {
    granted
        .net()
        .map(|g| NamedHost {
            host: g.host.to_string(),
            prefix: g.prefix.map(str::to_string),
        })
        .collect()
}

pub(in super::super) fn failed(id: u32, e: PostFailure) -> EventKind {
    use HttpFailClass as C;
    let class = match e {
        PostFailure::Refused => C::Refused,
        PostFailure::Network | PostFailure::Address(CheckError::Lookup) => C::Network,
        PostFailure::Timeout => C::Timeout,
        PostFailure::Tls => C::Tls,
        PostFailure::TooBig => C::TooBig,
        PostFailure::Redirect => C::Redirect,
        PostFailure::RateLimited => C::RateLimited,
        PostFailure::Address(CheckError::Refused(_)) => C::AddressRefused,
    };
    EventKind::HttpFailed { id, class }
}

impl Service for NetService {
    fn name(&self) -> &'static str {
        "net"
    }

    fn grants(&self) -> &'static [&'static str] {
        &["net", "user_server"]
    }

    fn on_action(&mut self, action: &Action, cx: &mut Cx<'_>) -> Outcome {
        let Action::NetRequest {
            id,
            host,
            method,
            path,
            content_type,
            authorization,
            body,
        } = action
        else {
            return Outcome::NotMine;
        };
        let request = NamedRequest {
            host: host.0.clone(),
            method: match method {
                HttpMethod::Get => Method::Get,
                HttpMethod::Post => Method::Post,
            },
            path: path.0.clone(),
            body_type: content_type.map(|t| match t {
                ContentType::Json => BodyType::Json,
                ContentType::Text => BodyType::Text,
            }),
            authorization: authorization.as_ref().map(|a| a.0.clone()),
            body: body.as_ref().map(|b| b.0.clone()),
        };
        match self.ask(*id, request, cx) {
            Ok(()) => Outcome::Taken,
            Err(e) => {
                cx.events.push(failed(*id, e));
                match e {
                    PostFailure::Refused | PostFailure::RateLimited => Outcome::Denied(e.code()),
                    _ => Outcome::Taken,
                }
            }
        }
    }

    /// What is under way ends by itself within its 20 s; its answer goes to no one.
    fn on_stop(&mut self, _: StopCause) {}
}

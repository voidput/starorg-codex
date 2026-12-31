//! The sign-in with the plugin: the app has the browser, the callback, the `state` and the code;
//! the plugin has the verifier and asks for the one exchange. And the two questions before
//! "Reconnect to the last room?", which are the app's alone.

use std::sync::{Arc, MutexGuard};
use std::time::{Duration, Instant};

use starorg_plugin_api::wasm::{EventKind, Opaque, SignInError as Wire};
use starorg_plugin_host::sandbox::Pushed;
use starorg_plugin_net::signin::CALLBACK_TIMEOUT;
use starorg_plugin_net::{CallbackListener, SignInError, SignInStart};
use starorg_relay::{ClientToken, MyRooms, RelayAddress, TokenGrant};

use super::link::{Link, Shared, SignIn, sign_in_result};
use crate::relay::{RelayAuth, SignInFail};

/// A plugin that was just switched on or restarted is waited for this long,
const START_WITHIN: Duration = Duration::from_secs(5);
/// its challenge this long,
const CHALLENGE_WITHIN: Duration = Duration::from_secs(10);
/// and the exchange (20 s for the post) this long.
const TOKEN_WITHIN: Duration = Duration::from_secs(45);
const LOOK_EVERY: Duration = Duration::from_millis(100);

const INTERRUPTED: &str = "Sign-in was interrupted. Sign in again.";
const NOT_RUNNING: &str = "the Telemetry relay plugin is not running";
const NO_ANSWER: &str = "the Telemetry relay plugin did not answer";

pub struct PluginAuth(pub Arc<Link>);

/// The sign-in with this number; gone with it, and what waited for it starts.
struct Turn<'a> {
    link: &'a Link,
    no: u64,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.link.lock().sign_in_over(self.link, self.no);
    }
}

fn failed(why: &str) -> SignInFail {
    SignInFail::Failed(why.into())
}

fn wire(e: &SignInError) -> Wire {
    match e {
        SignInError::Listen(_) => Wire::Listen,
        SignInError::Timeout => Wire::Timeout,
        SignInError::Cancelled => Wire::Cancelled,
        SignInError::Denied => Wire::Denied,
        SignInError::StateMismatch => Wire::StateMismatch,
        SignInError::BadCallback => Wire::BadCallback,
        SignInError::Random => Wire::Random,
        SignInError::InvalidParams => Wire::InvalidParams,
    }
}

impl PluginAuth {
    /// Waits under the link's lock until `look` has an answer; `None` at the end of `within`.
    fn wait<T>(
        &self,
        within: Duration,
        cancel: &dyn Fn() -> bool,
        mut look: impl FnMut(&mut Shared) -> Option<Result<T, SignInFail>>,
    ) -> Option<Result<T, SignInFail>> {
        let end = Instant::now() + within;
        let mut s: MutexGuard<'_, Shared> = self.0.lock();
        loop {
            if cancel() {
                return Some(Err(SignInFail::Cancelled));
            }
            if let Some(out) = look(&mut s) {
                return Some(out);
            }
            if Instant::now() >= end {
                return None;
            }
            let waited = self.0.changed.wait_timeout(s, LOOK_EVERY);
            s = waited.unwrap_or_else(std::sync::PoisonError::into_inner).0;
        }
    }

    /// Asks the plugin's instance for a sign-in to `relay`.
    fn begin(&self, relay: &RelayAddress, cancel: &dyn Fn() -> bool) -> Result<u64, SignInFail> {
        let random = super::super::plugin::random()
            .ok_or_else(|| failed("no secure random numbers available"))?;
        self.wait(START_WITHIN, cancel, |s| {
            if !s.has_runner() {
                return Some(Err(failed(NOT_RUNNING)));
            }
            let inst = s.inst.as_ref()?;
            // A number is never used twice: an answer names the sign-in it is for.
            let no = s.sign_ins + 1;
            let q = SignIn {
                no,
                inst: inst.no,
                relay: relay.clone(),
                challenge: None,
                pending: None,
                token: None,
                failed: None,
            };
            let asked = inst.sink.push(EventKind::SignIn {
                random: Opaque(random.clone()),
            });
            match asked {
                Pushed::Queued | Pushed::Replaced => {
                    (s.sign_in, s.sign_ins) = (Some(q), no);
                    Some(Ok(no))
                }
                // Being restarted, or behind.
                Pushed::Over | Pushed::Full => None,
                Pushed::Denied => Some(Err(failed(
                    "the Telemetry relay plugin has no permission to sign in",
                ))),
            }
        })
        .unwrap_or_else(|| Err(failed(NO_ANSWER)))
    }

    /// Is the sign-in `no` still the one of the instance that runs?
    fn stands(s: &Shared, no: u64) -> bool {
        let inst = s.inst.as_ref().map(|i| i.no);
        s.sign_in
            .as_ref()
            .is_some_and(|q| q.no == no && Some(q.inst) == inst)
    }

    fn tell(&self, no: u64, error: Option<Wire>) {
        let s = self.0.lock();
        if Self::stands(&s, no)
            && let Some(i) = &s.inst
        {
            i.sink.push(sign_in_result(error));
        }
    }
}

impl RelayAuth for PluginAuth {
    fn sign_in(
        &self,
        relay: &RelayAddress,
        open: &dyn Fn(&str) -> Result<(), String>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<TokenGrant, SignInFail> {
        let no = self.begin(relay, cancel)?;
        let _turn = Turn { link: &self.0, no };
        let challenge = self
            .wait(CHALLENGE_WITHIN, cancel, |s| {
                if !Self::stands(s, no) {
                    return Some(Err(failed(INTERRUPTED)));
                }
                s.sign_in.as_ref()?.challenge.clone().map(Ok)
            })
            .unwrap_or_else(|| Err(failed(NO_ANSWER)))?;

        let interrupted = || !Self::stands(&self.0.lock(), no);
        let browser = || {
            let listener = CallbackListener::bind()?;
            let start = SignInStart::new(relay, listener.port(), &challenge)?;
            if let Err(e) = open(start.url()) {
                return Ok(Err(format!("cannot open the browser: {e}")));
            }
            let code = listener.wait(start.state(), CALLBACK_TIMEOUT, &|| {
                cancel() || interrupted()
            })?;
            Ok(Ok(start.into_pending(code)))
        };
        let pending = match browser() {
            Ok(Ok(pending)) => pending,
            Ok(Err(why)) => {
                self.tell(no, Some(Wire::Cancelled));
                return Err(SignInFail::Failed(why));
            }
            Err(SignInError::Cancelled) if cancel() => {
                self.tell(no, Some(Wire::Cancelled));
                return Err(SignInFail::Cancelled);
            }
            Err(SignInError::Cancelled) => return Err(failed(INTERRUPTED)),
            Err(e) => {
                self.tell(no, Some(wire(&e)));
                return Err(SignInFail::Failed(e.to_string()));
            }
        };
        {
            let mut s = self.0.lock();
            if !Self::stands(&s, no) {
                return Err(failed(INTERRUPTED));
            }
            if let Some(q) = &mut s.sign_in {
                q.pending = Some(pending);
            }
        }
        self.tell(no, None);

        let token: ClientToken = self
            .wait(TOKEN_WITHIN, cancel, |s| {
                if !Self::stands(s, no) {
                    return Some(Err(failed(INTERRUPTED)));
                }
                let q = s.sign_in.as_mut()?;
                match (q.token.take(), q.failed.take()) {
                    (Some(t), _) => Some(Ok(t)),
                    (None, Some(why)) => Some(Err(SignInFail::Failed(why))),
                    (None, None) => None,
                }
            })
            .unwrap_or_else(|| Err(failed(NO_ANSWER)))?;
        let claims = token.claims();
        let exp = claims.as_ref().map_or(0, |c| c.exp);
        Ok(TokenGrant {
            exp,
            refresh_until: exp,
            id: claims.as_ref().map(|c| c.sub.clone()).unwrap_or_default(),
            name: claims.map(|c| c.name).unwrap_or_default(),
            token,
        })
    }

    /// The plugin renews ([`Self::renews`]).
    fn refresh(&self, _: &RelayAddress, _: &ClientToken) -> Result<TokenGrant, String> {
        Err("the plugin renews the sign-in".into())
    }

    fn renews(&self) -> bool {
        false
    }

    fn answers(&self, relay: &RelayAddress) -> Result<(), String> {
        let policy = self.0.policy(relay);
        let answer = self.0.rooms.answers(relay, &policy);
        answer.map_err(|e| e.to_string())
    }

    fn my_rooms(&self, relay: &RelayAddress, token: &ClientToken) -> MyRooms {
        let stored_under = token.origin().unwrap_or_default();
        let policy = self.0.policy(relay);
        self.0
            .rooms
            .my_rooms(relay, token, stored_under, &policy)
            .unwrap_or_else(|e| MyRooms::Unreachable(e.to_string()))
    }
}

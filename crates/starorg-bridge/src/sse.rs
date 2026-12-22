//! Server-sent events: what the app pushes to one open stream.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};

/// One encoded event, cheap to clone: encode once, send to every client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent(Arc<[u8]>);

impl SseEvent {
    /// An unnamed event (`data:` lines only); clients read these as `message`.
    pub fn data(data: &str) -> Self {
        Self::build(None, data)
    }

    /// A named event (`event: <name>`). CR and LF are removed from the name.
    pub fn named(event: &str, data: &str) -> Self {
        Self::build(Some(event), data)
    }

    /// A comment line, ignored by clients; keeps a quiet stream from looking dead.
    pub fn comment(text: &str) -> Self {
        let text: String = text.chars().filter(|c| *c != '\r' && *c != '\n').collect();
        Self(format!(": {text}\n\n").into_bytes().into())
    }

    /// A `retry:` line: how long a browser waits before it reconnects on its own (ms).
    pub fn retry(ms: u32) -> Self {
        Self(format!("retry: {ms}\n\n").into_bytes().into())
    }

    fn build(event: Option<&str>, data: &str) -> Self {
        let mut out = String::new();
        if let Some(name) = event {
            let name: String = name.chars().filter(|c| *c != '\r' && *c != '\n').collect();
            out.push_str("event: ");
            out.push_str(&name);
            out.push('\n');
        }
        // Every line of the data gets its own `data:` field; CR LF and lone CR count as line
        // ends, as the SSE parser on the other side reads them.
        let normal = data.replace("\r\n", "\n").replace('\r', "\n");
        for line in normal.split('\n') {
            out.push_str("data: ");
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
        Self(out.into_bytes().into())
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// The stream this sender fed has ended: the client went away or the server stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the event stream has ended")]
pub struct SseClosed;

/// The app's end of one open event stream. Dropping every clone ends the stream (the server
/// closes the connection once the queued events are written).
#[derive(Debug, Clone)]
pub struct SseSender {
    pub(crate) id: u64,
    pub(crate) tx: SyncSender<SseEvent>,
    pub(crate) closed: Arc<AtomicBool>,
}

impl SseSender {
    /// A number unique to this stream for the life of the server.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Queues an event for this client. When the client's queue is full (a slow client), the
    /// event is dropped and the call still succeeds: the next snapshot replaces it, and a
    /// client that stays stuck is cut off by the write timeout.
    pub fn send(&self, event: &SseEvent) -> Result<(), SseClosed> {
        if self.is_closed() {
            return Err(SseClosed);
        }
        match self.tx.try_send(event.clone()) {
            Ok(()) | Err(TrySendError::Full(_)) => Ok(()),
            Err(TrySendError::Disconnected(_)) => Err(SseClosed),
        }
    }

    /// Whether the client went away (or the server stopped).
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

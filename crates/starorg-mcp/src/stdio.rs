//! The stdio transport: one JSON-RPC message per line on stdin, one answer per line on
//! stdout, nothing else on stdout (logs go to stderr). Ends at end of input.

use crate::protocol::{Handled, MAX_WAITS, Server};
use serde_json::Value;
use std::io::{BufRead, Read, Write};
use std::sync::{Mutex, PoisonError};

/// The longest message one line may hold: the HTTP transport's body limit, and far more than
/// any tool call needs.
const MAX_LINE: usize = 1 << 20;

/// The one client of this transport, for its waits.
const SESSION: &str = "stdio";

/// Serve until `input` ends. `on_request` sees each handled request (for logs). A line that
/// is not a message (broken JSON, bytes that are not UTF-8, longer than [`MAX_LINE`]) is
/// answered with an error and the next one is read: only the end of input ends the server.
///
/// Messages are answered in order, but a call that waits for the player
/// ([`Server::start_wait`]) runs in a thread of its own and is answered when it is done. The end of
/// input ends the waits without an answer.
pub fn serve(
    server: &Server,
    mut input: impl BufRead,
    output: impl Write + Send,
    on_request: impl FnMut(&Handled) + Send,
) -> std::io::Result<()> {
    let out = Mutex::new((output, on_request));
    // One line at a time, whichever thread has it.
    let send = |answer: Option<Value>, log: &[Handled]| -> std::io::Result<()> {
        let mut out = out.lock().unwrap_or_else(PoisonError::into_inner);
        for h in log {
            (out.1)(h);
        }
        if let Some(a) = answer {
            // serde_json never puts a raw newline inside a JSON text.
            writeln!(out.0, "{a}")?;
            out.0.flush()?;
        }
        Ok(())
    };
    std::thread::scope(|scope| {
        // However the reading ends: the scope joins the waits, so they have to end too.
        let _end = EndWaits(server);
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = input
                .by_ref()
                .take(MAX_LINE as u64 + 1)
                .read_until(b'\n', &mut line)?;
            if n == 0 {
                return Ok(());
            }
            let mut log = Vec::new();
            let answer = if n > MAX_LINE && line.last() != Some(&b'\n') {
                skip_line(&mut input)?;
                Some(server.unreadable("message longer than 1 MiB"))
            } else {
                match std::str::from_utf8(&line) {
                    // Some editors and shells put a byte order mark before the first message.
                    Ok(t) => match t.trim_start_matches('\u{feff}').trim() {
                        "" => continue,
                        t => match serde_json::from_str::<Value>(t) {
                            Err(e) => Some(server.unreadable(&e.to_string())),
                            Ok(msg) => {
                                if let Some(ticket) =
                                    server.start_wait(Some(SESSION), &msg, MAX_WAITS)
                                {
                                    let send = &send;
                                    scope.spawn(move || {
                                        let mut log = Vec::new();
                                        let a =
                                            server.handle_wait(&msg, ticket, &|| false, &mut log);
                                        // A client that does not read any more ends its input too.
                                        let _ = send(a, &log);
                                    });
                                    continue;
                                }
                                server.handle_from(Some(SESSION), &msg, &mut log)
                            }
                        },
                    },
                    Err(_) => Some(server.unreadable("the message is not UTF-8")),
                }
            };
            send(answer, &log)?;
        }
    })
}

struct EndWaits<'a>(&'a Server);

impl Drop for EndWaits<'_> {
    fn drop(&mut self) {
        self.0.end_waits(SESSION);
    }
}

/// Throws away the rest of a line without holding it.
fn skip_line(input: &mut impl BufRead) -> std::io::Result<()> {
    loop {
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            return Ok(());
        }
        let end = buf.iter().position(|b| *b == b'\n');
        let n = end.map_or(buf.len(), |i| i + 1);
        input.consume(n);
        if end.is_some() {
            return Ok(());
        }
    }
}

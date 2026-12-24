//! The stdio transport: one JSON-RPC message per line on stdin, one answer per line on
//! stdout, nothing else on stdout (logs go to stderr). Ends at end of input.

use crate::protocol::{Handled, Server};
use std::io::{BufRead, Read, Write};

/// The longest message one line may hold: the HTTP transport's body limit, and far more than
/// any tool call needs.
const MAX_LINE: usize = 1 << 20;

/// Serve until `input` ends. `on_request` sees each handled request (for logs). A line that
/// is not a message (broken JSON, bytes that are not UTF-8, longer than [`MAX_LINE`]) is
/// answered with an error and the next one is read: only the end of input ends the server.
pub fn serve(
    server: &Server,
    mut input: impl BufRead,
    mut output: impl Write,
    mut on_request: impl FnMut(&Handled),
) -> std::io::Result<()> {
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
                    t => server.handle_text(t, &mut log),
                },
                Err(_) => Some(server.unreadable("the message is not UTF-8")),
            }
        };
        for h in &log {
            on_request(h);
        }
        if let Some(a) = answer {
            // serde_json never puts a raw newline inside a JSON text.
            writeln!(output, "{a}")?;
            output.flush()?;
        }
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

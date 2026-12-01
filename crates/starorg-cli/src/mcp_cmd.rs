//! `starorg-codex mcp [--channel NAME] [--http [--port N]]`: the experimental local MCP
//! server, over stdio (the client starts it) or over HTTP on 127.0.0.1 (it keeps running).
//!
//! Over stdio, stdout carries the protocol only; status lines go to stderr (none with
//! `--quiet`). Over HTTP, stdout carries how to connect (one JSON object with `--json`).
//! `--setup-prompt` prints a prompt that has Claude Code connect itself.
//! Datasets are extracted on first use by this same binary started as
//! `mcp-extract-worker` (one dataset per process) and cached under the app cache folder.

use crate::commands::fail;
use crate::{GlobalOpts, exit};
use starorg_core::appdirs::AppDirs;
use starorg_core::discovery::DiscoveryRequest;
use starorg_mcp::worker::ProcessExtractor;
use std::process::ExitCode;
use std::sync::Arc;

/// `--http`: where to listen and whether to print the paste-in prompt for the run.
#[derive(Debug, Clone, Copy)]
pub struct Http {
    /// 0 = any free port.
    pub port: u16,
    pub prompt: bool,
}

/// The token of an HTTP run when the user gives one (so a saved client config keeps working
/// across starts).
pub const TOKEN_ENV: &str = "STARORG_MCP_TOKEN";

/// `--for`: which Claude the paste-in prompt is written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum PromptFor {
    /// Claude Code: it runs the steps itself.
    Code,
    /// The Claude chat app (Claude Desktop): it walks the person through the steps.
    Chat,
}

/// `mcp --setup-prompt`: the prompt for the stdio server.
pub fn print_setup_prompt(g: &GlobalOpts, who: PromptFor) -> ExitCode {
    let prompt = match who {
        PromptFor::Code => starorg_mcp::setup::STDIO_PROMPT,
        PromptFor::Chat => starorg_mcp::setup::CHAT_PROMPT,
    };
    if g.json {
        println!(
            "{}",
            serde_json::json!({ "schema": crate::commands::JSON_SCHEMA, "command": "mcp",
                "transport": "stdio",
                "for": match who { PromptFor::Code => "code", PromptFor::Chat => "chat" },
                "setup_prompt": prompt })
        );
    } else {
        print!("{prompt}");
    }
    ExitCode::from(exit::OK)
}

/// The run's token: `STARORG_MCP_TOKEN` when set (refused when it is short or has anything but
/// letters and digits), else a random one.
fn http_token() -> Result<String, String> {
    match std::env::var(TOKEN_ENV) {
        Ok(t) if !t.is_empty() => {
            if t.len() < 32 || !t.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(format!("{TOKEN_ENV} must be 32 or more letters and digits"));
            }
            Ok(t)
        }
        _ => starorg_mcp::http::new_token(),
    }
}

/// Serve over HTTP until the process is stopped.
fn serve_http(g: &GlobalOpts, server: starorg_mcp::protocol::Server, http: Http) -> ExitCode {
    let token = match http_token() {
        Ok(t) => t,
        Err(e) => return fail(g, exit::USAGE, "usage", &e),
    };
    let quiet = g.quiet;
    let on_request: starorg_mcp::http::OnRequest = Arc::new(move |r| {
        if !quiet && let Some(tool) = &r.tool {
            eprintln!("  {tool}: {} in {} ms", r.status, r.millis);
        }
    });
    let srv = match starorg_mcp::http::HttpServer::start(server, http.port, token, Some(on_request))
    {
        Ok(s) => s,
        Err(e) => {
            return fail(
                g,
                exit::ERROR,
                "error",
                &format!("cannot listen on 127.0.0.1:{}: {e}", http.port),
            );
        }
    };
    let (url, token) = (srv.url(), srv.token().to_string());
    let add = starorg_mcp::setup::claude_code_http(&url, &token);
    let prompt = http
        .prompt
        .then(|| starorg_mcp::setup::http_prompt(&url, &token));
    if g.json {
        println!(
            "{}",
            serde_json::json!({ "schema": crate::commands::JSON_SCHEMA, "command": "mcp",
                "transport": "http", "url": url, "token": token, "claude_code": add,
                "setup_prompt": prompt })
        );
    } else {
        println!("MCP server: {url}");
        println!("Token:      {token}");
        println!("Claude Code: {add}");
        match &prompt {
            Some(p) => println!("\nPaste this into Claude Code:\n\n{p}"),
            None => println!("A prompt that has Claude Code connect itself: add --setup-prompt"),
        }
        println!("Running until stopped (Ctrl+C).");
    }
    use std::io::Write;
    let _ = std::io::stdout().flush();
    // The server answers on its own thread; this one only keeps the process alive.
    loop {
        std::thread::park();
    }
}

/// `limit`: bytes per extraction worker (`--memory-limit`), `None` = no limit. `http`: serve
/// over HTTP instead of stdio.
pub fn run(
    g: &GlobalOpts,
    channel: Option<&str>,
    limit: Option<u64>,
    http: Option<Http>,
) -> ExitCode {
    let Some(dirs) = AppDirs::from_env() else {
        return fail(
            g,
            exit::ERROR,
            "error",
            "cannot find the home directory for the app folders",
        );
    };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            return fail(
                g,
                exit::ERROR,
                "error",
                &format!("cannot find own binary: {e}"),
            );
        }
    };
    let req = DiscoveryRequest {
        game_dir: g.game_dir.clone(),
        prefix: g.prefix.clone(),
    };
    // MCP clients extract without anyone clicking: background work (the server itself
    // only answers requests).
    let extractor = ProcessExtractor::new(exe)
        .with_limit(Arc::new(move || limit))
        .with_priority(starorg_core::background::Priority::Background);
    let mut cfg = starorg_mcp::config_from_env(&req, &dirs, Arc::new(extractor));
    if let Some(ch) = channel {
        if !cfg.channels.iter().any(|c| c.name.eq_ignore_ascii_case(ch)) {
            let have: Vec<&str> = cfg.channels.iter().map(|c| c.name.as_str()).collect();
            return fail(
                g,
                exit::NOT_FOUND,
                "not-found",
                &format!("channel {ch} not found (have: {})", have.join(", ")),
            );
        }
        cfg.default_channel = Some(ch.to_string());
    }
    let quiet = g.quiet;
    if !quiet {
        let names: Vec<&str> = cfg.channels.iter().map(|c| c.name.as_str()).collect();
        eprintln!(
            "starorg-codex mcp: experimental, read-only; channels {} (cache {}; memory limit per extraction {})",
            if names.is_empty() {
                "none found".to_string()
            } else {
                names.join(", ")
            },
            cfg.cache_dir.display(),
            limit.map_or("none".to_string(), starorg_core::memlimit::human)
        );
    }
    let notify: starorg_mcp::store::Notify = Arc::new(move |m: String| {
        if !quiet {
            eprintln!("{m}");
        }
    });
    let server = starorg_mcp::server(cfg, Some(notify));
    if let Some(http) = http {
        return serve_http(g, server, http);
    }
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    match starorg_mcp::stdio::serve(&server, stdin.lock(), stdout.lock(), |_| {}) {
        Ok(()) => ExitCode::from(exit::OK),
        Err(e) => {
            eprintln!("starorg-codex mcp: {e}");
            ExitCode::from(exit::ERROR)
        }
    }
}

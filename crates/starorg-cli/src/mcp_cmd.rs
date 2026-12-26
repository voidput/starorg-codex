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
    /// Connections answered at once (`--max-connections`).
    pub max_connections: usize,
}

/// The token of an HTTP run when the user gives one (so a saved client config keeps working
/// across starts). Server side only: Claude Code reads the token from
/// `setup::CLIENT_TOKEN_ENV`, so a client variable left in a shell profile never fixes it.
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

/// The run's token and whether it is fixed: `STARORG_MCP_TOKEN` when set (refused when it is
/// short or has anything but letters and digits), else a random one.
fn http_token() -> Result<(String, bool), String> {
    match std::env::var(TOKEN_ENV) {
        Ok(t) if !t.is_empty() => {
            if t.len() < 32 || !t.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(format!("{TOKEN_ENV} must be 32 or more letters and digits"));
            }
            Ok((t, true))
        }
        _ => starorg_mcp::http::new_token().map(|t| (t, false)),
    }
}

/// A status line on stderr. Unlike `eprintln!`, which panics when stderr is gone: a client
/// may close it (or be gone itself) while the server still answers.
macro_rules! log_line {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($t)*);
    }};
}

/// Serve over HTTP until the process is stopped.
fn serve_http(g: &GlobalOpts, server: starorg_mcp::protocol::Server, http: Http) -> ExitCode {
    let (token, fixed_token) = match http_token() {
        Ok(t) => t,
        Err(e) => return fail(g, exit::USAGE, "usage", &e),
    };
    let quiet = g.quiet;
    let on_request: starorg_mcp::http::OnRequest = Arc::new(move |r| {
        if !quiet && let Some(tool) = &r.tool {
            log_line!("  {tool}: {} in {} ms", r.status, r.millis);
        }
    });
    let srv = match starorg_mcp::http::HttpServer::start_limited(
        server,
        http.port,
        token,
        Some(on_request),
        http.max_connections,
    ) {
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
    let add = starorg_mcp::setup::claude_code_http(&url);
    let prompt = http.prompt.then(|| starorg_mcp::setup::http_prompt(&url));
    if g.json {
        println!(
            "{}",
            serde_json::json!({ "schema": crate::commands::JSON_SCHEMA, "command": "mcp",
                "transport": "http", "url": url, "token": token, "fixed_token": fixed_token,
                "claude_code": add, "setup_prompt": prompt })
        );
    } else {
        println!("MCP server: {url}");
        println!("Token:      {token}");
        if fixed_token {
            println!("            (fixed token from {TOKEN_ENV}, not new at this start)");
        }
        println!("Claude Code: {add}");
        println!(
            "             (start Claude Code with the token in {})",
            starorg_mcp::setup::CLIENT_TOKEN_ENV
        );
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

/// How long one build's dump downloads may take in all (a standalone server has nothing
/// else to read, so longer than the app's).
#[cfg(feature = "online")]
const ONLINE_BUDGET: std::time::Duration = std::time::Duration::from_secs(600);

/// `--online`: the published dumps as the source of every dataset not extracted here. With
/// no install found, dump-only channels of the newest published builds.
#[cfg(feature = "online")]
fn go_online(cfg: &mut starorg_mcp::store::StoreConfig) -> Result<(), String> {
    use starorg_mcp::prebuilt::DumpPrebuilt;
    let p = DumpPrebuilt::new(
        Box::new(starorg_net::GitHubTransport::new()),
        Arc::new(|| true),
    )
    .with_check_transport(Box::new(starorg_net::GitHubTransport::quick()))
    .with_budget(ONLINE_BUDGET);
    cfg.prebuilt = Some(Arc::new(p));
    cfg.serve_dumps = true;
    cfg.published = Some(Arc::new(starorg_mcp::online::ReleaseList::new(
        starorg_net::GitHubTransport::new(),
    )));
    let online_cache = cfg.cache_dir.join("online");
    let uex = UexOnline::from_env()?;
    // The shop files the app downloads (where_to_buy, shop_inventory, the sources' shop
    // lines), fetched here in the background and shared by every server on this cache.
    let market = online_cache.join("uex-market");
    refresh_market(market.clone(), uex.token.clone());
    cfg.uex_dir = Some(market);
    cfg.uex_api = Some(Arc::new(starorg_mcp::online::uex::CachedUex::new(
        uex,
        online_cache.join("uex"),
    )));
    cfg.wiki_api = Some(Arc::new(starorg_mcp::online::wiki::CachedWiki::new(
        WikiOnline(starorg_net::web::JsonGet::new(
            &starorg_mcp::online::wiki::HOSTS,
        )),
        online_cache.join("wiki"),
    )));
    if cfg.channels.is_empty() {
        let gh = starorg_net::GitHubTransport::new();
        cfg.channels = starorg_mcp::online::dump_channels_saved(
            &gh,
            &|| gh.feed_releases().map_err(|e| e.to_string()),
            &online_cache.join("dump-channels.json"),
        )?;
    }
    Ok(())
}

/// UEX Corp's API for the uex_* tools, with the token of `UEX_TOKEN` when set (from the
/// environment only, never from a tool's arguments).
/// How old the UEX market files may get before a server fetches them again.
#[cfg(feature = "online")]
const MARKET_TTL: std::time::Duration = std::time::Duration::from_secs(6 * 3600);

/// A fetch older than this is taken as dead and its lock ignored.
#[cfg(feature = "online")]
const MARKET_LOCK_TTL: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Fetch the UEX market files into `dir` in the background when they are missing or older
/// than [`MARKET_TTL`]. One server fetches at a time (a lock file beside them); the others,
/// and the tools until the files are there, go on without them. A refused token is retried
/// without it (the endpoints are public).
#[cfg(feature = "online")]
fn refresh_market(dir: std::path::PathBuf, token: Option<String>) {
    use starorg_net::uex;
    let age = |p: &std::path::Path| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
    };
    let fresh = |f: &str| age(&dir.join(f)).is_some_and(|a| a < MARKET_TTL);
    if fresh(uex::PRICES_FILE) && fresh(uex::VEHICLE_PRICES_FILE) {
        return;
    }
    // The lock holds the fetching server's process id: a server that ended mid-fetch (a
    // short session) leaves a lock the next one may take at once.
    let lock = dir.join(".fetching");
    let holder_alive = std::fs::read_to_string(&lock)
        .ok()
        .and_then(|p| p.trim().parse::<u32>().ok())
        .is_none_or(|pid| {
            !cfg!(target_os = "linux") || std::path::Path::new(&format!("/proc/{pid}")).exists()
        });
    if holder_alive && age(&lock).is_some_and(|a| a < MARKET_LOCK_TTL) {
        return;
    }
    let _ = std::fs::remove_file(&lock);
    let taken = std::fs::create_dir_all(&dir).is_ok()
        && std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
            .and_then(|mut f| {
                use std::io::Write;
                write!(f, "{}", std::process::id())
            })
            .is_ok();
    if !taken {
        return;
    }
    std::thread::spawn(move || {
        let t = uex::HttpTransport::new();
        let r = match uex::fetch_market(&t, &dir, token.as_deref()) {
            Err(uex::UexError::Token(_)) if token.is_some() => uex::fetch_market(&t, &dir, None),
            r => r,
        };
        match r {
            Ok(rep) => log_line!(
                "starorg-codex mcp: UEX market prices fetched ({} item prices, {} terminals)",
                rep.prices,
                rep.terminals
            ),
            Err(e) => log_line!("starorg-codex mcp: UEX market prices not fetched: {e}"),
        }
        let v = match uex::fetch_vehicle_prices(&t, &dir, token.as_deref()) {
            Err(uex::UexError::Token(_)) if token.is_some() => {
                uex::fetch_vehicle_prices(&t, &dir, None)
            }
            r => r,
        };
        match v {
            Ok((buy, rent)) => log_line!(
                "starorg-codex mcp: UEX vehicle prices fetched ({buy} for sale, {rent} for rent)"
            ),
            Err(e) => log_line!("starorg-codex mcp: UEX vehicle prices not fetched: {e}"),
        }
        let _ = std::fs::remove_file(&lock);
    });
}

#[cfg(feature = "online")]
struct UexOnline {
    transport: starorg_net::uex::HttpTransport,
    token: Option<String>,
}

#[cfg(feature = "online")]
impl UexOnline {
    fn from_env() -> Result<Self, String> {
        let token = match std::env::var("UEX_TOKEN") {
            Ok(t) => starorg_net::uex::clean_token(&t).map_err(|e| format!("UEX_TOKEN: {e}"))?,
            Err(_) => None,
        };
        Ok(Self {
            transport: starorg_net::uex::HttpTransport::new(),
            token,
        })
    }
}

#[cfg(feature = "online")]
impl starorg_mcp::online::uex::UexApi for UexOnline {
    fn rows(&self, endpoint: &str) -> Result<Vec<serde_json::Value>, String> {
        starorg_net::uex::rows_with_fallback(&self.transport, endpoint, self.token.as_deref())
            .map_err(|e| e.to_string())
    }
    fn has_token(&self) -> bool {
        self.token.is_some()
    }
}

#[cfg(feature = "online")]
struct WikiOnline(starorg_net::web::JsonGet);

#[cfg(feature = "online")]
impl starorg_mcp::online::wiki::WikiApi for WikiOnline {
    fn get(&self, url: &str) -> Result<serde_json::Value, String> {
        self.0.get(url)
    }
}

#[cfg(not(feature = "online"))]
fn go_online(_cfg: &mut starorg_mcp::store::StoreConfig) -> Result<(), String> {
    Err(
        "this build of starorg-codex has no network support (built without the online feature)"
            .into(),
    )
}

/// `limit`: bytes per extraction worker (`--memory-limit`), `None` = no limit. `http`: serve
/// over HTTP instead of stdio. `online`: [`go_online`].
pub fn run(
    g: &GlobalOpts,
    channel: Option<&str>,
    limit: Option<u64>,
    http: Option<Http>,
    online: bool,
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
    if online && let Err(e) = go_online(&mut cfg) {
        return fail(g, exit::ERROR, "error", &e);
    }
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
        let drafts = starorg_mcp::designs::allowed(&dirs);
        let names: Vec<&str> = cfg.channels.iter().map(|c| c.name.as_str()).collect();
        log_line!(
            "starorg-codex mcp: experimental, {}; channels {} (cache {}; memory limit per extraction {})",
            if drafts {
                "game data read-only, cockpit design drafts allowed (you save them in the app)"
            } else {
                "read-only"
            },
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
            log_line!("{m}");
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
            log_line!("starorg-codex mcp: {e}");
            ExitCode::from(exit::ERROR)
        }
    }
}

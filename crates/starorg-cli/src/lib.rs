//! Command-line interface: `run(args) -> ExitCode` and the `starorg-codex` binary
//! (spec 8).
//!
//! The CLI never opens a window, needs no display, and links no GTK, WebView or HTTP client.

mod apply_cmds;
mod asset_cmds;
mod blueprint_cmds;
mod commands;
mod dev_cmds;
mod fleet_cmds;
mod gamedata_cmd;
mod hook_cmds;
mod mcp_cmd;
mod mem_opts;
mod obtain_src;
mod patch_repo_cmds;
mod patch_text_check;
mod sync_cmds;
mod version_cmd;

use clap::{Args, Parser, Subcommand};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Exit codes (spec 8).
pub use starorg_core::apply::exit;

#[derive(Debug, Parser)]
#[command(
    name = "starorg-codex",
    version,
    about = "Enhanced Star Citizen strings"
)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalOpts,
    #[command(subcommand)]
    pub command: Command,
}

/// Global options (spec 8).
#[derive(Debug, Clone, Default, Args)]
pub struct GlobalOpts {
    /// Install root (the folder that contains LIVE). Skips discovery.
    #[arg(long, global = true, value_name = "PATH")]
    pub game_dir: Option<PathBuf>,
    /// Linux: Wine prefix to look in. Defaults to $WINEPREFIX when set.
    #[arg(long, global = true, value_name = "PATH")]
    pub prefix: Option<PathBuf>,
    /// One JSON object on stdout; logs go to stderr.
    #[arg(long, global = true)]
    pub json: bool,
    /// Errors only.
    #[arg(long, global = true)]
    pub quiet: bool,
    /// Linux: desktop notification with the result (notify-send). Ignored on Windows.
    #[arg(long, global = true)]
    pub notify: bool,
    /// Force a fresh extraction.
    #[arg(long, global = true)]
    pub no_cache: bool,
    /// Go on with new, empty settings although settings from before version 0.3 were never
    /// moved (the old folders stay untouched). Without it such a start stops and says how to
    /// keep them.
    #[arg(long, global = true)]
    pub start_fresh: bool,
    /// Test hook: use this file as the stock global.ini instead of extracting Data.p4k.
    #[cfg(feature = "test-hooks")]
    #[arg(long, global = true, hide = true, value_name = "FILE")]
    pub test_stock_ini: Option<PathBuf>,
    /// Test hook: GameData JSON to go with `--test-stock-ini` (default: empty GameData).
    #[cfg(feature = "test-hooks")]
    #[arg(long, global = true, hide = true, value_name = "FILE")]
    pub test_gamedata: Option<PathBuf>,
    /// Test hook: obtain hints (ObtainHints JSON) instead of the MCP datasets; a file that
    /// cannot be read is the warning a failed dataset gives.
    #[cfg(feature = "test-hooks")]
    #[arg(long, global = true, hide = true, value_name = "FILE")]
    pub test_obtain_hints: Option<PathBuf>,
    /// Test hook: sleep this many milliseconds between writing global.ini and recording it.
    #[cfg(feature = "test-hooks")]
    #[arg(long, global = true, hide = true, value_name = "MS")]
    pub test_pause_after_write_ms: Option<u64>,
    /// Test hook: sleep this many milliseconds before the user.cfg step.
    #[cfg(feature = "test-hooks")]
    #[arg(long, global = true, hide = true, value_name = "MS")]
    pub test_pause_before_cfg_ms: Option<u64>,
    /// Test hook: before the user.cfg step, create `<PATH>.reached` and wait until PATH exists.
    #[cfg(feature = "test-hooks")]
    #[arg(long, global = true, hide = true, value_name = "PATH")]
    pub test_pause_before_cfg_until: Option<std::path::PathBuf>,
    /// Test hook: `--test-stock-ini` takes this many milliseconds to load, ignoring the time
    /// budget (an extraction phase that never checks it).
    #[cfg(feature = "test-hooks")]
    #[arg(long, global = true, hide = true, value_name = "MS")]
    pub test_slow_load_ms: Option<u64>,
    /// Test hook: with `--test-obtain-hints`, building the hints takes this many
    /// milliseconds and the hooks see them only once built (a slow first build).
    #[cfg(feature = "test-hooks")]
    #[arg(long, global = true, hide = true, value_name = "MS")]
    pub test_slow_obtain_ms: Option<u64>,
}

impl GlobalOpts {
    /// `--test-stock-ini` (only in builds with the `test-hooks` feature).
    pub fn test_stock_ini(&self) -> Option<&std::path::Path> {
        #[cfg(feature = "test-hooks")]
        return self.test_stock_ini.as_deref();
        #[cfg(not(feature = "test-hooks"))]
        None
    }

    /// `--test-gamedata` (only in builds with the `test-hooks` feature).
    pub fn test_gamedata(&self) -> Option<&std::path::Path> {
        #[cfg(feature = "test-hooks")]
        return self.test_gamedata.as_deref();
        #[cfg(not(feature = "test-hooks"))]
        None
    }

    /// `--test-obtain-hints` (only in builds with the `test-hooks` feature).
    pub fn test_obtain_hints(&self) -> Option<&std::path::Path> {
        #[cfg(feature = "test-hooks")]
        return self.test_obtain_hints.as_deref();
        #[cfg(not(feature = "test-hooks"))]
        None
    }

    /// `--test-pause-before-cfg-until` (only in builds with the `test-hooks` feature).
    pub fn test_pause_before_cfg_until(&self) -> Option<&std::path::Path> {
        #[cfg(feature = "test-hooks")]
        return self.test_pause_before_cfg_until.as_deref();
        #[cfg(not(feature = "test-hooks"))]
        None
    }

    /// `--test-pause-before-cfg-ms` (only in builds with the `test-hooks` feature).
    pub fn test_pause_before_cfg_ms(&self) -> Option<u64> {
        #[cfg(feature = "test-hooks")]
        return self.test_pause_before_cfg_ms;
        #[cfg(not(feature = "test-hooks"))]
        None
    }

    /// `--test-slow-obtain-ms` (only in builds with the `test-hooks` feature).
    pub fn test_slow_obtain_ms(&self) -> Option<u64> {
        #[cfg(feature = "test-hooks")]
        return self.test_slow_obtain_ms;
        #[cfg(not(feature = "test-hooks"))]
        None
    }

    /// `--test-slow-load-ms` (only in builds with the `test-hooks` feature).
    pub fn test_slow_load_ms(&self) -> Option<u64> {
        #[cfg(feature = "test-hooks")]
        return self.test_slow_load_ms;
        #[cfg(not(feature = "test-hooks"))]
        None
    }

    /// `--test-pause-after-write-ms` (only in builds with the `test-hooks` feature).
    pub fn test_pause_after_write_ms(&self) -> Option<u64> {
        #[cfg(feature = "test-hooks")]
        return self.test_pause_after_write_ms;
        #[cfg(not(feature = "test-hooks"))]
        None
    }
}

/// `(--channel <NAME> | --all)`.
#[derive(Debug, Clone, Args)]
pub struct ChannelSel {
    #[arg(long, value_name = "NAME", conflicts_with = "all")]
    pub channel: Option<String>,
    /// Every set-up channel of the install.
    #[arg(long)]
    pub all: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List installs and channels with branch, game version and change number.
    Channels,
    /// Write the output for a channel to a file; touch nothing else.
    Build {
        #[arg(long, value_name = "NAME")]
        channel: String,
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Give up after this many seconds (exit 3).
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
        /// Enhancement preset: recommended (default), minimal or everything.
        #[arg(long, value_name = "NAME", conflicts_with_all = ["profile", "no_enhancements"])]
        preset: Option<String>,
        /// A profile.toml (`preset = ...` plus an optional `[enhance]` table).
        #[arg(long, value_name = "FILE", conflicts_with = "no_enhancements")]
        profile: Option<PathBuf>,
        /// Write the stock text unchanged (byte-identical to the file in Data.p4k).
        #[arg(long)]
        no_enhancements: bool,
        /// Owned blueprints of the active character, for `[Owned]` markers: an owned-set
        /// JSON (`{"entries": {...}}`) or a JSON list of names.
        #[arg(long, value_name = "FILE")]
        owned_blueprints: Option<PathBuf>,
        /// Also write the coverage report (spec 13) to this file.
        #[arg(long, value_name = "FILE")]
        coverage_out: Option<PathBuf>,
        /// Also write every generated edit (key, category, record, added text) as JSON.
        #[arg(long, value_name = "FILE")]
        edits_out: Option<PathBuf>,
        /// Ship order and renames from a ship-names.toml (addendum §6.4), used as given:
        /// nothing is written unless it says `enabled = true`.
        #[arg(long, value_name = "FILE", conflicts_with = "no_enhancements")]
        ship_names: Option<PathBuf>,
    },
    /// Write a channel's GameData (items, ships, contracts, ...) as JSON to a file.
    Gamedata {
        #[arg(long, value_name = "NAME")]
        channel: String,
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Give up after this many seconds (exit 3).
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
    },
    /// Set up a channel: consent to write into it, and pick a starting profile.
    Setup {
        #[arg(long, value_name = "NAME")]
        channel: String,
        /// Start from a preset.
        #[arg(long, value_parser = ["recommended", "minimal", "everything"], required_unless_present = "copy_from", conflicts_with = "copy_from")]
        preset: Option<String>,
        /// Copy the profile of another channel.
        #[arg(long, value_name = "CH")]
        copy_from: Option<String>,
        /// Agree to replace another g_language value in user.cfg with english.
        #[arg(long)]
        switch_language: bool,
        /// Confirm. Without it, setup only says what it would do (exit 6).
        #[arg(long)]
        yes: bool,
    },
    /// Build and apply the enhanced global.ini to a channel.
    Apply {
        #[command(flatten)]
        sel: ChannelSel,
        /// Do nothing when the status is Applied.
        #[arg(long)]
        if_stale: bool,
        /// Run up to validation and preflight; write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Use this profile file instead of the channel's profile.toml.
        #[arg(long, value_name = "FILE")]
        profile: Option<PathBuf>,
        /// Give up when the budget runs out before the write phase (exit 3).
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
        /// Whose owned blueprints to mark: a name or geid, `auto` or `any`. Default: the
        /// channel setting (`blueprints use`).
        #[arg(long, value_name = "NAME|GEID")]
        character: Option<String>,
    },
    /// Applied, Stale, Changed by another tool, or Not applied, per channel.
    Status {
        #[arg(long, value_name = "NAME")]
        channel: Option<String>,
    },
    /// Remove StarOrg changes: back to stock.
    Remove {
        #[command(flatten)]
        sel: ChannelSel,
        /// Also remove a global.ini from another tool (it is backed up first).
        #[arg(long)]
        yes: bool,
    },
    /// Put a backup back.
    Restore {
        #[arg(long, value_name = "NAME")]
        channel: String,
        #[arg(long, value_name = "ID")]
        backup: String,
        /// Restore a backup made for another build.
        #[arg(long)]
        allow_build_mismatch: bool,
    },
    /// List a channel's backups.
    Backups {
        #[arg(long, value_name = "NAME")]
        channel: String,
    },
    /// List patches and, when a cached extraction exists, their outcome. `repos` and
    /// `check` manage patch repositories.
    #[command(args_conflicts_with_subcommands = true)]
    Patches {
        #[arg(long, value_name = "NAME")]
        channel: Option<String>,
        #[command(subcommand)]
        cmd: Option<PatchesCmd>,
    },
    /// Report installs, paths, casing, links, other tools' traces. Changes nothing.
    Doctor,
    /// Version and build details. No network: the app's Settings checks for updates.
    Version,
    /// LUG Helper launch hooks: run them, or add/remove them in the hook scripts.
    Hook {
        #[command(subcommand)]
        cmd: HookCmd,
    },
    /// Owned blueprints per character: log scan, Smart Citizen import, active character.
    Blueprints {
        #[command(subcommand)]
        cmd: BlueprintCmd,
    },
    /// Your fleet (RSI+ / FleetYards / FleetView export or a list) for ship order and names.
    Fleet {
        #[command(subcommand)]
        cmd: FleetCmd,
    },
    /// StarOrg Tools environment and what to sync (shared with the app). The CLI itself never
    /// connects; `--import-game-log off` also stops `blueprints scan` and `hook postexit`
    /// from reading the logs.
    Sync {
        #[command(subcommand)]
        cmd: SyncCmd,
    },
    /// Developer tools: DataCore records as JSON, type exports, type counts, game files,
    /// models and sounds. Read only on the game; writes only where --out says.
    Dev {
        #[command(subcommand)]
        cmd: DevCmd,
        /// Memory limit in GB for this run (default: the app's setting, else 5 GB or half the
        /// RAM; 0 = none). A model export estimated above it is refused; a run that grows
        /// past it is stopped with a message.
        #[arg(
            long,
            value_name = "GB",
            env = "STARORG_MEMORY_LIMIT_GB",
            global = true
        )]
        memory_limit: Option<String>,
    },
    /// Experimental: a local MCP server with read-only game data tools (search, item, where
    /// to buy/found, how to obtain, missions, compare, strings, diff). On stdin/stdout by
    /// default (the client starts it); `--http` serves it on 127.0.0.1 until stopped. For
    /// Claude Code / Claude Desktop; see docs/mcp.md. Reads only; no network.
    Mcp {
        /// Serve over HTTP on 127.0.0.1 and keep running (Ctrl+C stops it), instead of
        /// stdin/stdout. Prints the address, the token and the command that connects Claude
        /// Code (which reads the token from STARORG_MCP_CLIENT_TOKEN). The token is new at
        /// every start unless STARORG_MCP_TOKEN gives one (32 or more letters and digits).
        #[arg(long)]
        http: bool,
        /// Standalone mode: also read the published game data dumps over HTTPS, so the tools
        /// answer without a game install (newest LIVE and PTU builds; descriptions are not in
        /// the dumps). With an install, dumps fill in what is not extracted yet. Without this
        /// flag nothing is ever downloaded.
        #[arg(long)]
        online: bool,
        /// With --http: the port (default: any free port).
        #[arg(long, value_name = "PORT", requires = "http")]
        port: Option<u16>,
        /// With --http: connections answered at once, more wait, then get 503 (default 8). Raise
        /// it for a server many clients share, such as one behind an MCP gateway.
        #[arg(long, value_name = "N", requires = "http", value_parser = clap::value_parser!(u16).range(1..=1024))]
        max_connections: Option<u16>,
        /// Print a prompt to paste into Claude Code that sets this server up, then exit.
        /// With --http: start the server and print the prompt for that run.
        #[arg(long)]
        setup_prompt: bool,
        /// With --setup-prompt: who the prompt is for. `code`: Claude Code, which runs the
        /// steps itself. `chat`: the Claude chat app (Claude Desktop), which walks you
        /// through them.
        #[arg(
            long = "for",
            value_name = "code|chat",
            value_enum,
            default_value = "code",
            requires = "setup_prompt"
        )]
        prompt_for: mcp_cmd::PromptFor,
        /// Default channel for tools that are not given one (default: the app's default
        /// channel, else LIVE).
        #[arg(long, value_name = "NAME")]
        channel: Option<String>,
        /// Memory limit in GB for each extraction worker (default: the app's setting, else
        /// 5 GB or half the RAM; 0 = none). A dataset measured above it is refused.
        #[arg(long, value_name = "GB", env = "STARORG_MEMORY_LIMIT_GB")]
        memory_limit: Option<String>,
    },
    /// Internal: extract one Data.p4k in a separate process (spec 3.3).
    #[command(hide = true)]
    ExtractWorker {
        #[arg(long)]
        p4k: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Read only the stock global.ini (skip DataCore).
        #[arg(long)]
        ini_only: bool,
        /// Also write keyrefs.json (the loc-reference pass for Strings grouping).
        #[arg(long, conflicts_with = "ini_only")]
        keyrefs: bool,
        /// Test hook: panic inside the guarded extraction.
        #[arg(long, hide = true)]
        test_panic: bool,
        /// Test hook: never finish.
        #[arg(long, hide = true, conflicts_with = "test_panic")]
        test_hang: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum PatchesCmd {
    /// Patch repositories: list them with their pins and waiting updates, or change the
    /// list. The CLI never connects: it reads what the app downloaded.
    Repos {
        #[command(subcommand)]
        cmd: Option<ReposCmd>,
    },
    /// Check a patch repository's folder (patch-repo.toml and patches/*.patch.toml or
    /// *.patch2.toml) with
    /// the rules and limits for downloaded repositories. Reads no data folder; exits 1 on
    /// any error. With --strings, also runs every patch against that game text and exits 1
    /// when an entry is missing, target-changed or in conflict.
    Check {
        /// The repository's root folder.
        dir: PathBuf,
        /// The game's text to check every patch against: a global.ini or a
        /// game-strings-english.json (not a redacted published dump).
        #[arg(long, value_name = "FILE")]
        strings: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ReposCmd {
    /// Add a repository (https://github.com/<owner>/<name>), switched off and not reviewed:
    /// the app shows its content for review before anything applies.
    Add { url: String },
    /// Remove an added repository, its downloaded files and its patch switches.
    Remove { url: String },
    /// Switch a repository on (the official address works too). An added repository must
    /// have been reviewed in the app first.
    Enable { url: String },
    /// Switch a repository off: its patches are not applied; its files are kept.
    Disable { url: String },
    /// Show the waiting update of an added repository. Changes nothing without --yes.
    Accept {
        url: String,
        /// The commit of the update you reviewed: its full id or its first 7 or more hex
        /// digits, as the review prints it. Another waiting update is refused.
        #[arg(long, value_name = "SHA")]
        commit: Option<String>,
        /// Accept the update shown (needs --commit).
        #[arg(long, requires = "commit")]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum SyncCmd {
    /// Show the environment and the switches.
    Status,
    /// Change the environment or switches; the rest stay as they are.
    Set {
        /// production (starorg.tools) or dev (dev.starorg.tools). A bare `sync set` with no
        /// flags saves $STARORG_ENV instead; any other `sync set` leaves the environment alone.
        #[arg(long, value_name = "ENV")]
        environment: Option<String>,
        /// Read Game.log for new blueprints (app, `blueprints scan`, `hook postexit`).
        #[arg(long, value_enum, value_name = "on|off")]
        import_game_log: Option<sync_cmds::OnOff>,
        /// App: push owned blueprints to StarOrg Tools.
        #[arg(long, value_enum, value_name = "on|off")]
        push: Option<sync_cmds::OnOff>,
        /// App: pull owned blueprints from StarOrg Tools.
        #[arg(long, value_enum, value_name = "on|off")]
        pull: Option<sync_cmds::OnOff>,
        /// App: pull the StarOrg Tools hangar into the fleet.
        #[arg(long, value_enum, value_name = "on|off")]
        pull_fleet: Option<sync_cmds::OnOff>,
        /// App: sync by itself after the game exits (the post-exit hook leaves it a note).
        #[arg(long, value_enum, value_name = "on|off")]
        auto: Option<sync_cmds::OnOff>,
    },
}

/// Hook script locations (default: `sc-prelaunch.sh` / `sc-postexit.sh` in the Wine prefix).
#[derive(Debug, Clone, Default, Args)]
pub struct HookScripts {
    #[arg(long, value_name = "FILE")]
    pub prelaunch_script: Option<PathBuf>,
    #[arg(long, value_name = "FILE")]
    pub postexit_script: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub enum HookCmd {
    /// Before launch: re-apply every set-up channel whose build, game data or settings
    /// changed. Never fails the launch: exits 0 except on usage errors.
    Prelaunch {
        /// Time budget in seconds (default 60).
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
    },
    /// After exit: read new "Received Blueprint" lines from the logs, then re-apply what is
    /// stale. Never fails: exits 0 except on usage errors.
    Postexit {
        /// Time budget in seconds (default 120).
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
    },
    /// The post-exit background job (started by `hook postexit`, detached): finish what the
    /// hook left for later (game data of a new build, the WHERE TO GET datasets), at the
    /// lowest priority, one at a time, stopping as soon as the game starts.
    #[command(hide = true)]
    Background {
        /// Ignored (the hook's own `--timeout`, passed along).
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
    },
    /// Add the StarOrg block to the hook scripts (backed up first; the rest is kept).
    Install {
        #[command(flatten)]
        scripts: HookScripts,
        /// Call this binary by absolute path [default: the `starorg-codex` found on PATH, by
        /// its absolute path; a PATH lookup at launch when none is found].
        #[arg(long, value_name = "PATH")]
        bin: Option<PathBuf>,
    },
    /// Remove the StarOrg block from the hook scripts (backed up first).
    Uninstall {
        #[command(flatten)]
        scripts: HookScripts,
    },
    /// Show whether the hook scripts carry the StarOrg block.
    Status {
        #[command(flatten)]
        scripts: HookScripts,
        /// Compare against the block `install --bin PATH` would write.
        #[arg(long, value_name = "PATH")]
        bin: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum BlueprintCmd {
    /// Read new blueprint lines from Game.log and logbackups (incremental).
    Scan {
        /// Default: every channel.
        #[arg(long, value_name = "NAME")]
        channel: Option<String>,
    },
    /// Characters seen in a channel's logs.
    Characters {
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
    },
    /// A character's owned blueprints.
    List {
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        /// Name or geid. Default: the channel setting.
        #[arg(long, value_name = "NAME|GEID")]
        character: Option<String>,
    },
    /// Pick whose owned blueprints apply marks: `auto`, `any`, or a name or geid.
    Use {
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        #[arg(value_name = "auto|any|NAME|GEID")]
        character: String,
    },
    /// Import Smart Citizen's blueprint tracker export (owned-blueprints.json).
    Import {
        #[arg(value_name = "FILE")]
        file: PathBuf,
        #[arg(long, value_name = "NAME|GEID")]
        character: String,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        /// Print the report; write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Re-import: drop what an earlier Smart Citizen import added and this export no
        /// longer has (entries from the logs or StarOrg Tools stay).
        #[arg(long)]
        replace: bool,
        /// Test hook: blueprint names to match against (`id<TAB>name` per line) instead of
        /// GameData.
        #[cfg(feature = "test-hooks")]
        #[arg(long, hide = true, value_name = "FILE")]
        test_catalog: Option<PathBuf>,
    },
    /// Import the Smart Citizen export again: the last file imported on this channel unless
    /// FILE is given. Same options as `import`.
    Reimport {
        #[arg(value_name = "FILE")]
        file: Option<PathBuf>,
        #[arg(long, value_name = "NAME|GEID")]
        character: String,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        replace: bool,
        #[cfg(feature = "test-hooks")]
        #[arg(long, hide = true, value_name = "FILE")]
        test_catalog: Option<PathBuf>,
    },
    /// Re-read every log of a channel from the start and rebuild the blueprints found there.
    /// Imported and StarOrg entries stay unless --replace.
    Rescan {
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        /// Print what would change; write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Start every set again: only what the logs show, and what you added by hand, is kept.
        #[arg(long)]
        replace: bool,
    },
    /// Reset a character's owned blueprints (after a wipe): everything received so far goes,
    /// from every source, and old logs or exports do not bring it back. New ones are added
    /// as before. The store is backed up first.
    Reset {
        #[arg(long, value_name = "NAME|GEID")]
        character: String,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        /// Keep what was received after this time (UTC): a date (2026-05-01) or a full time
        /// (2026-05-01T10:00:00Z). Default: now, nothing is kept.
        #[arg(long, value_name = "DATE")]
        before: Option<String>,
        /// Print what would go; write nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

/// `--test-dcb <FILE>`: a raw DCB instead of the channel's Data.p4k (test hook).
#[derive(Debug, Clone, Default, Args)]
pub struct TestDcbArg {
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true, value_name = "FILE")]
    pub test_dcb: Option<PathBuf>,
}

impl From<TestDcbArg> for dev_cmds::TestDcb {
    fn from(a: TestDcbArg) -> Self {
        #[cfg(feature = "test-hooks")]
        return dev_cmds::TestDcb(a.test_dcb);
        #[cfg(not(feature = "test-hooks"))]
        {
            let _ = a;
            dev_cmds::TestDcb(None)
        }
    }
}

/// Developer mode from the command line (addendum 7.9): read only, no setting needed.
#[derive(Debug, Subcommand)]
pub enum DevCmd {
    /// One record as JSON on stdout (StarBreaker's form: references as relative paths).
    Record {
        /// A GUID, a record path or a record name.
        #[arg(value_name = "PATH|GUID|NAME")]
        what: String,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        /// One line instead of indented JSON.
        #[arg(long)]
        compact: bool,
        #[command(flatten)]
        test_dcb: TestDcbArg,
    },
    /// Every record of one struct type, streamed to a file as one JSON array.
    ExportType {
        #[arg(value_name = "TYPE")]
        name: String,
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        /// One compact record per line instead of one array.
        #[arg(long)]
        ndjson: bool,
        /// Main records only (sub-records of shared files left out).
        #[arg(long)]
        main_only: bool,
        #[command(flatten)]
        test_dcb: TestDcbArg,
    },
    /// Struct types with their record and main-record counts.
    Types {
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        #[command(flatten)]
        test_dcb: TestDcbArg,
    },
    /// Copy files out of Data.p4k: a file, a folder (with everything below it) or a glob
    /// (`*` within a folder, `**` across folders, `?` one character; `/` or `\`).
    Extract {
        #[arg(value_name = "P4K-PATH|GLOB", required = true)]
        paths: Vec<String>,
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// Textures (.dds with their mip files) as PNG, CryXmlB as XML.
        #[arg(long)]
        convert: bool,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        #[command(flatten)]
        test_p4k: TestP4kArg,
    },
    /// An entity (ship, vehicle, weapon, item) as one GLB, through StarBreaker's exporter.
    ExportModel {
        /// A GUID, a record name (`EntityClassDefinition.AEGS_Javelin`) or its short name.
        #[arg(value_name = "GUID|NAME")]
        what: String,
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// `full`: materials and textures, interiors, lights. `print`: geometry only, no
        /// interior, no lights (for 3D prints).
        #[arg(long, value_name = "PRESET", default_value = "full", value_parser = ["full", "print"])]
        preset: String,
        /// Level of detail, 0 = most (default: 1 for full, 0 for print).
        #[arg(long, value_name = "N")]
        lod: Option<u32>,
        /// Also write an STL next to the GLB (geometry, transforms baked, Z-up).
        #[arg(long)]
        stl: bool,
        /// Print only (experimental): also write a 3MF next to the GLB (for slicers: real
        /// size in metres, Z-up, shared vertices).
        #[arg(long = "3mf")]
        three_mf: bool,
        /// Full only: wear this paint, by its tag (`dev model-paints` lists them); default:
        /// the paint the default loadout fits.
        #[arg(long, value_name = "TAG")]
        paint: Option<String>,
        /// Full only: StarBreaker's layer materials too (experimental).
        #[arg(long)]
        layers: bool,
        #[command(flatten)]
        print: PrintArgs,
        /// Asset cache folder (default: the setting, else the app cache's `assets`).
        #[arg(long, value_name = "DIR")]
        cache_dir: Option<PathBuf>,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        #[command(flatten)]
        test_p4k: TestP4kArg,
    },
    /// Run the experimental 3D print processing on an existing GLB (one `export-model
    /// --preset print` wrote, or any GLB): the STL and/or 3MF go into DIR, named after the GLB.
    /// Reads no game files. Without --stl and --3mf, both are written.
    PrintGlb {
        #[arg(value_name = "GLB")]
        input: PathBuf,
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        #[arg(long)]
        stl: bool,
        #[arg(long = "3mf")]
        three_mf: bool,
        #[command(flatten)]
        print: PrintArgs,
    },
    /// The paints a ship can wear in a Full export (`export-model --paint TAG`), and the one
    /// its default loadout fits.
    ModelPaints {
        #[arg(value_name = "GUID|NAME")]
        what: String,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        #[command(flatten)]
        test_p4k: TestP4kArg,
    },
    /// Ship deck map, trial (2.1 spike): cut a ship's interior into decks by floor height and
    /// place markers (doors, beds, seats, terminals, ...) and item ports on them. Writes
    /// `<ship>-deckmap.json` (and with --svg one SVG per deck) into DIR, and reports the
    /// time taken and the peak memory. Reads Data.p4k like `export-model` (a big ship needs
    /// several GB: close the game first), or with --glb an existing GLB and no game files.
    Deckmap {
        /// A GUID, a record name or its short name (`RSI_Constellation_Andromeda`); with
        /// --glb, only the name the output files carry.
        #[arg(value_name = "GUID|NAME")]
        what: String,
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// Read this GLB (one `export-model` or `--keep-glb` wrote) instead of Data.p4k.
        #[arg(long, value_name = "FILE")]
        glb: Option<PathBuf>,
        /// Also write the exported GLB into DIR (to look at, or to rerun with --glb).
        #[arg(long)]
        keep_glb: bool,
        /// Also write one SVG per deck (outline and markers, seen from above).
        #[arg(long)]
        svg: bool,
        /// Level of detail of the export, 0 = most.
        #[arg(long, value_name = "N", default_value_t = 1)]
        lod: u32,
        /// The ship's up axis in the export (StarBreaker's GLB read back: z).
        #[arg(long, value_name = "AXIS", default_value = "z", value_parser = ["x", "y", "z"])]
        up: String,
        /// Which triangles can be floor: the interior containers', all, or auto (the
        /// interior's, all when it holds no floor).
        #[arg(long, value_name = "WHICH", default_value = "auto", value_parser = ["auto", "interior", "all"])]
        geometry: String,
        /// Floor area a deck needs, m².
        #[arg(long, value_name = "M2", default_value_t = 8.0)]
        min_deck_area: f32,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        #[command(flatten)]
        test_p4k: TestP4kArg,
    },
    /// A record's sounds (its audio triggers and its default loadout's) as standard audio
    /// files: Vorbis .ogg, PCM and IMA ADPCM .wav, Opus .opus; other codecs stay .wem.
    ExportSounds {
        #[arg(value_name = "GUID|NAME")]
        what: String,
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// Also write the original .wem next to each converted file.
        #[arg(long)]
        wem: bool,
        /// List the triggers and sounds (each with its codec and the file it becomes); write
        /// nothing.
        #[arg(long)]
        list: bool,
        /// Asset cache folder (default: the setting, else the app cache's `assets`).
        #[arg(long, value_name = "DIR")]
        cache_dir: Option<PathBuf>,
        #[arg(long, value_name = "NAME", default_value = "LIVE")]
        channel: String,
        #[command(flatten)]
        test_p4k: TestP4kArg,
    },
}

/// The experimental 3D print processing of the STL/3MF (`dev export-model --preset print`,
/// `dev print-glb`): every option off by default; the model always sits on the bed.
#[derive(Debug, Clone, Default, Args)]
pub struct PrintArgs {
    /// (experimental) Scale so the longest side is N millimetres (3MF in millimetres).
    #[arg(
        long,
        value_name = "N",
        conflicts_with = "scale_ratio",
        help_heading = "3D print (experimental)"
    )]
    pub fit_mm: Option<f32>,
    /// (experimental) Scale 1:N of the real size (100 = 1:100), in millimetres.
    #[arg(long, value_name = "N", help_heading = "3D print (experimental)")]
    pub scale_ratio: Option<u32>,
    /// (experimental) The printer's build volume in mm, XxYxZ [default: 256x256x256].
    #[arg(long, value_name = "XxYxZ", help_heading = "3D print (experimental)")]
    pub bed: Option<String>,
    /// (experimental) Shrink the model to fit the bed when larger.
    #[arg(long, help_heading = "3D print (experimental)")]
    pub shrink_to_bed: bool,
    /// (experimental) Leave out loose parts whose bounding-box diagonal is under MM at print
    /// size (e.g. 1).
    #[arg(long, value_name = "MM", help_heading = "3D print (experimental)")]
    pub drop_small: Option<f32>,
    /// (experimental) Rebuild as one closed solid from voxels of RES mm (0.1, 0.2 or 0.4;
    /// default 0.2). Needs --fit-mm, --scale-ratio or --shrink-to-bed.
    #[arg(long, value_name = "RES", num_args = 0..=1, default_missing_value = "0.2", help_heading = "3D print (experimental)")]
    pub solid: Option<f32>,
    /// (experimental) Grow thin parts to at least MM (e.g. 0.8). Needs --solid.
    #[arg(long, value_name = "MM", help_heading = "3D print (experimental)")]
    pub thicken: Option<f32>,
    /// (experimental) Hollow with WALL mm walls and a DRAIN mm drain hole (default 3; 0 =
    /// none), e.g. 2 or 2,3. Needs --solid.
    #[arg(
        long,
        value_name = "WALL[,DRAIN]",
        help_heading = "3D print (experimental)"
    )]
    pub hollow: Option<String>,
    /// (experimental) Peg holes of MM diameter (3, 5 or 6; 8 mm deep) across the split
    /// cuts, plus a stand hole in the underside. Needs --solid (without --split: only the
    /// stand hole).
    #[arg(long, value_name = "MM", help_heading = "3D print (experimental)")]
    pub peg: Option<f32>,
    /// (experimental) Cut the solid into pieces that fit the bed, with 2 mm alignment pin
    /// holes across each cut (unless --peg). Needs --solid.
    #[arg(long, help_heading = "3D print (experimental)")]
    pub split: bool,
    /// (experimental) One 3MF object per material group (hull, glass, ...) with a colour.
    #[arg(long, help_heading = "3D print (experimental)")]
    pub multicolor: bool,
    /// (experimental) Simplify to about N triangles in all (e.g. 200000).
    #[arg(long, value_name = "N", help_heading = "3D print (experimental)")]
    pub simplify: Option<u32>,
    /// (experimental) Export without the ship's weapons (changes the GLB).
    #[arg(long, help_heading = "3D print (experimental)")]
    pub no_weapons: bool,
}

impl PrintArgs {
    /// Whether any print flag is given.
    pub fn any(&self) -> bool {
        self.fit_mm.is_some()
            || self.scale_ratio.is_some()
            || self.bed.is_some()
            || self.shrink_to_bed
            || self.drop_small.is_some()
            || self.solid.is_some()
            || self.thicken.is_some()
            || self.hollow.is_some()
            || self.peg.is_some()
            || self.split
            || self.multicolor
            || self.simplify.is_some()
            || self.no_weapons
    }

    /// The options these flags ask for, checked ([`PrintOptions::validate`]); the error is a
    /// usage message.
    pub fn options(&self) -> Result<starorg_data::assets::print::PrintOptions, String> {
        use starorg_data::assets::print::{DEFAULT_DRAIN_MM, Hollow, PrintOptions, ScaleMode};
        let scale = match (self.fit_mm, self.scale_ratio) {
            (Some(_), Some(_)) => return Err("--fit-mm and --scale-ratio go alone".into()),
            (Some(f), None) => ScaleMode::FitMm(f),
            (None, Some(r)) => ScaleMode::Ratio(r),
            (None, None) => ScaleMode::None,
        };
        let mut o = PrintOptions {
            scale,
            ..PrintOptions::default()
        };
        if let Some(b) = &self.bed {
            o.bed_mm = parse_bed(b)?;
        }
        o.shrink_to_bed = self.shrink_to_bed;
        o.drop_small_mm = self.drop_small;
        if let Some(r) = self.solid {
            o.solid = true;
            o.solid_res_mm = r;
        }
        o.thicken_mm = self.thicken;
        if let Some(h) = &self.hollow {
            let mut it = h.split(',').map(str::trim);
            let num = |s: Option<&str>, what: &str| -> Result<Option<f32>, String> {
                s.filter(|s| !s.is_empty())
                    .map(|s| {
                        s.parse::<f32>()
                            .map_err(|_| format!("--hollow {h:?}: {what} is not a number"))
                    })
                    .transpose()
            };
            let wall = num(it.next(), "WALL")?
                .ok_or_else(|| format!("--hollow {h:?}: give WALL or WALL,DRAIN in mm"))?;
            let drain = num(it.next(), "DRAIN")?.unwrap_or(DEFAULT_DRAIN_MM);
            if it.next().is_some() {
                return Err(format!("--hollow {h:?}: give WALL or WALL,DRAIN in mm"));
            }
            o.hollow = Some(Hollow {
                wall_mm: wall,
                drain_mm: drain,
            });
        }
        o.peg_mm = self.peg;
        o.split = self.split;
        o.multicolor = self.multicolor;
        o.simplify_tris = self.simplify;
        o.no_weapons = self.no_weapons;
        o.validate()?;
        Ok(o)
    }
}

/// `256x256x256` (or `X`, `*`, `,` between) -> [256.0; 3].
pub fn parse_bed(s: &str) -> Result<[f32; 3], String> {
    let parts: Vec<&str> = s.split(['x', 'X', '*', ',']).map(str::trim).collect();
    let bad = || format!("--bed {s:?}: give XxYxZ in mm, e.g. 256x256x256");
    let [x, y, z] = parts.as_slice() else {
        return Err(bad());
    };
    let n = |v: &str| v.parse::<f32>().map_err(|_| bad());
    Ok([n(x)?, n(y)?, n(z)?])
}

/// `--test-p4k`: a synthetic archive instead of the install's (test builds only).
#[derive(Debug, Clone, Default, Args)]
pub struct TestP4kArg {
    #[cfg(feature = "test-hooks")]
    #[arg(long, hide = true, value_name = "FILE")]
    pub test_p4k: Option<PathBuf>,
}

impl TestP4kArg {
    pub fn get(&self) -> Option<PathBuf> {
        #[cfg(feature = "test-hooks")]
        return self.test_p4k.clone();
        #[cfg(not(feature = "test-hooks"))]
        None
    }
}

#[derive(Debug, Subcommand)]
pub enum FleetCmd {
    /// Import a fleet: HangarXPLOR JSON or CSV (RSI+ "Export fleet", FleetYards, FleetView,
    /// hangar.link) or a plain list, one ship per line. Replaces the fleet list unless
    /// --merge; --prune also drops sold ships from the ship-names list. Writes only the app's own files; reads the game read-only.
    Import {
        /// The file, or `-` for stdin.
        #[arg(value_name = "FILE|-")]
        file: PathBuf,
        /// Print the report; write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Add to the current fleet (count = the larger) instead of replacing it.
        #[arg(long)]
        merge: bool,
        /// Remove all ships first: replace the fleet and drop the ships of the shared
        /// ship-names list that this import does not have. Ships that stay keep their
        /// group, rename and place. Refused when no ship matches.
        #[arg(long, conflicts_with = "merge")]
        prune: bool,
        #[arg(long, value_name = "FORMAT", default_value = "auto",
              value_parser = ["auto", "xplor-json", "xplor-csv", "text"])]
        format: String,
        /// The build whose ships to match against (default: the default channel, else LIVE).
        #[arg(long, value_name = "NAME")]
        channel: Option<String>,
    },
    /// The fleet file, the ship-names settings in use for a channel, and the listed ships
    /// in order with their final names.
    List {
        #[arg(long, value_name = "NAME")]
        channel: Option<String>,
    },
    /// Match an unmatched or ambiguous row by hand: a hull id, or `none` (not in the game).
    Match {
        #[arg(value_name = "ROW NAME")]
        name: String,
        #[arg(value_name = "HULL|none")]
        hull: String,
        #[arg(long, value_name = "NAME")]
        channel: Option<String>,
    },
    /// Forget the imported fleet (hand matches and the ship order are kept).
    Clear,
}

/// Where pre-0.3.0 app folders still are (starorg_core::old_folders), on stderr: for `status`
/// and `doctor`, and for every command while old settings wait for a move.
fn say_app_folders(cmd: &Command) {
    use starorg_core::old_folders;
    if (matches!(cmd, Command::Status { .. } | Command::Doctor) || old_folders::never_moved())
        && let Some(line) = old_folders::notice(&old_folders::find())
    {
        eprintln!("starorg-codex: {line}");
    }
    // A cache folder set by STARORG_CACHE_DIR but not used is said, never silently.
    if let Some(w) = starorg_core::appdirs::cache_override().warning() {
        eprintln!("starorg-codex: warning: {w}");
    }
}

/// Settings from before 0.3 that nothing has moved (starorg_core::old_folders::waiting): stop
/// before any command creates the new folders, unless `--start-fresh`, which creates them
/// empty and goes on. `version` and `doctor` create nothing and go on (they say where the old
/// folders are).
fn old_folders_gate(cli: &Cli) -> Option<ExitCode> {
    use starorg_core::old_folders;
    if matches!(cli.command, Command::Version | Command::Doctor) {
        return None;
    }
    let waiting = old_folders::waiting_now();
    if waiting.is_empty() {
        return None;
    }
    if !cli.global.start_fresh {
        let all = old_folders::find();
        let said = old_folders::stop_notice(&waiting, &all, old_folders::Asker::Cli);
        return Some(commands::fail(
            &cli.global,
            exit::ERROR,
            "old_folders",
            &said,
        ));
    }
    match old_folders::start_fresh(&waiting) {
        Ok(()) => None,
        Err(e) => Some(commands::fail(
            &cli.global,
            exit::ERROR,
            "old_folders",
            &format!("could not create the new app folders: {e}"),
        )),
    }
}

/// The priority of a run of `cmd`: the launch hooks run in the background (lowest priority,
/// few threads), so does anything started with `STARORG_PRIORITY=background` (a script or
/// timer running `apply --all --if-stale`); everything else is user-started work at
/// below-normal priority. `None` for the extraction worker, which takes its caller's from
/// the environment.
pub fn process_priority(cmd: &Command) -> Option<starorg_core::background::Priority> {
    use starorg_core::background::Priority;
    match cmd {
        Command::ExtractWorker { .. } => None,
        Command::Hook {
            cmd: HookCmd::Prelaunch { .. } | HookCmd::Postexit { .. } | HookCmd::Background { .. },
        } => Some(Priority::Background),
        _ => Some(Priority::from_env()),
    }
}

/// What may still run as root or elevated: `version` and `doctor` (which says why the rest is
/// refused), both read only. `--help` never gets this far. The hidden worker modes (this
/// `extract-worker` and the MCP worker, which returns before this check) follow their
/// parent's decision: only a run that passed this check starts one. Started by hand they are
/// not covered; they write only to the `--out` folder they are given.
pub fn allowed_when_elevated(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::Version | Command::Doctor | Command::ExtractWorker { .. }
    )
}

/// Parse `args` (including the program name) and run. Never panics on bad input.
pub fn run<I, T>(args: I) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    // The MCP server's extraction worker: one dataset per process (starorg_mcp::worker).
    if let Some(code) = starorg_mcp::worker::worker_main(&args) {
        return ExitCode::from(code as u8);
    }
    let cli = match Cli::try_parse_from(args) {
        Ok(c) => c,
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(if e.use_stderr() {
                exit::USAGE
            } else {
                exit::OK
            });
        }
    };
    // Root or elevated: refuse before anything reads or writes the app folders. The worker
    // skips the check (on Windows it starts `whoami.exe`, once per worker otherwise);
    // `version` and `doctor` still ask, so they look at no app folders as root.
    let elevated = !matches!(cli.command, Command::ExtractWorker { .. })
        && starorg_core::fsutil::elevation_blocks_apply();
    if elevated && !allowed_when_elevated(&cli.command) {
        return commands::fail(
            &cli.global,
            exit::ERROR,
            "elevated",
            &format!(
                "{}; run it as your normal user, without sudo or \"Run as administrator\"",
                starorg_core::fsutil::elevated_refusal()
            ),
        );
    }
    // How hard this run may use the machine (starorg_core::background): before any thread
    // starts, so every later thread and worker inherits it.
    match process_priority(&cli.command) {
        Some(p) => starorg_core::background::init_process(p),
        None => {
            starorg_core::background::arm_from_env();
        }
    }
    // `patches check` reads only the folder (and `--strings` file) it is given, never the app
    // folders.
    let reads_no_app_folders = matches!(
        cli.command,
        Command::ExtractWorker { .. }
            | Command::Patches {
                cmd: Some(PatchesCmd::Check { .. }),
                ..
            }
    );
    if !reads_no_app_folders && !elevated {
        if let Some(code) = old_folders_gate(&cli) {
            return code;
        }
        say_app_folders(&cli.command);
    }
    match cli.command {
        Command::Channels => commands::channels(&cli.global),
        Command::Build {
            channel,
            out,
            timeout,
            preset,
            profile,
            no_enhancements,
            owned_blueprints,
            coverage_out,
            edits_out,
            ship_names,
        } => commands::build(
            &cli.global,
            &commands::BuildArgs {
                channel: &channel,
                out: &out,
                timeout,
                preset,
                profile,
                no_enhancements,
                owned_blueprints,
                coverage_out,
                edits_out,
                ship_names,
            },
        ),
        Command::Gamedata {
            channel,
            out,
            timeout,
        } => gamedata_cmd::run(
            &cli.global,
            &gamedata_cmd::Args {
                channel: &channel,
                out: &out,
                timeout,
            },
        ),
        Command::Setup {
            channel,
            preset,
            copy_from,
            switch_language,
            yes,
        } => apply_cmds::setup(
            &cli.global,
            &channel,
            preset.as_deref(),
            copy_from.as_deref(),
            switch_language,
            yes,
        ),
        Command::Apply {
            sel,
            if_stale,
            dry_run,
            profile,
            timeout,
            character,
        } => apply_cmds::apply(
            &cli.global,
            &sel,
            if_stale,
            dry_run,
            profile,
            timeout,
            character,
        ),
        Command::Status { channel } => apply_cmds::status(&cli.global, channel.as_deref()),
        Command::Remove { sel, yes } => apply_cmds::remove(&cli.global, &sel, yes),
        Command::Restore {
            channel,
            backup,
            allow_build_mismatch,
        } => apply_cmds::restore(&cli.global, &channel, &backup, allow_build_mismatch),
        Command::Backups { channel } => apply_cmds::backups(&cli.global, &channel),
        Command::Patches { channel, cmd: None } => {
            apply_cmds::patches(&cli.global, channel.as_deref())
        }
        Command::Patches { cmd: Some(cmd), .. } => patch_repo_cmds::run(&cli.global, cmd),
        Command::Doctor => apply_cmds::doctor(&cli.global),
        Command::Version => version_cmd::version(&cli.global),
        Command::Hook { cmd } => hook_cmds::run(&cli.global, cmd),
        Command::Blueprints { cmd } => blueprint_cmds::run(&cli.global, cmd),
        Command::Fleet { cmd } => fleet_cmds::run(&cli.global, cmd),
        Command::Sync { cmd } => sync_cmds::run(&cli.global, cmd),
        Command::Dev { cmd, memory_limit } => {
            match mem_opts::resolve(&cli.global, memory_limit.as_deref()) {
                Ok(l) => {
                    mem_opts::arm_here(&cli.global, l, memory_limit.is_some());
                    dev_cmds::run(&cli.global, cmd)
                }
                Err(code) => code,
            }
        }
        Command::Mcp {
            http,
            online,
            port,
            max_connections,
            setup_prompt,
            prompt_for,
            channel,
            memory_limit,
        } => {
            if setup_prompt && http && prompt_for == mcp_cmd::PromptFor::Chat {
                return commands::fail(
                    &cli.global,
                    exit::USAGE,
                    "usage",
                    "--for chat is for the stdio server: leave out --http (the chat app starts the server itself)",
                );
            }
            if setup_prompt && !http {
                return mcp_cmd::print_setup_prompt(&cli.global, prompt_for);
            }
            let http = http.then(|| mcp_cmd::Http {
                port: port.unwrap_or(0),
                prompt: setup_prompt,
                max_connections: max_connections
                    .map_or(starorg_mcp::http::MAX_CONNECTIONS, usize::from),
            });
            match mem_opts::resolve(&cli.global, memory_limit.as_deref()) {
                Ok(l) => mcp_cmd::run(&cli.global, channel.as_deref(), l, http, online),
                Err(code) => code,
            }
        }
        Command::ExtractWorker {
            p4k,
            out,
            ini_only,
            keyrefs,
            test_panic,
            test_hang,
        } => {
            use starorg_data::worker::{TestHook, run_opts};
            // The worker writes only below --out; never inside the game or its prefix.
            let out_abs = commands::canonical_lenient(&out);
            let p4k_abs = commands::canonical_lenient(&p4k);
            // The channel folder (it holds build_manifest.id) and the whole Wine prefix.
            let mut protected: Vec<PathBuf> = p4k_abs
                .parent()
                .filter(|d| d.join("build_manifest.id").is_file())
                .map(Path::to_path_buf)
                .into_iter()
                .collect();
            protected.extend(starorg_core::discovery::enclosing_wine_prefix(&p4k_abs));
            if let Some(r) = protected.iter().find(|r| out_abs.starts_with(r)) {
                eprintln!(
                    "starorg-codex: --out {} is inside {}; refusing",
                    out_abs.display(),
                    r.display()
                );
                return ExitCode::from(exit::USAGE);
            }
            let hook = if test_panic {
                TestHook::Panic
            } else if test_hang {
                TestHook::Hang
            } else {
                TestHook::None
            };
            let opts = starorg_data::extract::Options { ini_only, keyrefs };
            ExitCode::from(run_opts(&p4k, &out, hook, opts) as u8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_core::background::Priority;

    fn allowed(args: &[&str]) -> bool {
        allowed_when_elevated(&Cli::try_parse_from(args).unwrap().command)
    }

    /// As root or elevated only `version`, `doctor` and the worker run; every writer is
    /// refused at start.
    #[test]
    fn elevated_runs_only_read_only_commands() {
        assert!(allowed(&["x", "version"]));
        assert!(allowed(&["x", "doctor"]));
        assert!(allowed(&[
            "x",
            "extract-worker",
            "--p4k",
            "a",
            "--out",
            "b"
        ]));
        assert!(!allowed(&["x", "apply", "--all"]));
        assert!(!allowed(&["x", "hook", "install"]));
        assert!(!allowed(&["x", "hook", "prelaunch"]));
        assert!(!allowed(&["x", "status"]));
        assert!(!allowed(&["x", "mcp"]));
    }

    fn priority_of(args: &[&str]) -> Option<Priority> {
        let cli = Cli::try_parse_from(args).unwrap();
        process_priority(&cli.command)
    }

    /// The launch hooks run in the background; the worker takes its caller's priority;
    /// everything else is user-started (unless `STARORG_PRIORITY` says otherwise, which
    /// this test does not set).
    #[test]
    fn hooks_run_in_the_background() {
        if std::env::var_os(starorg_core::background::ENV_PRIORITY).is_some() {
            return;
        }
        let b = Some(Priority::Background);
        assert_eq!(priority_of(&["x", "hook", "postexit"]), b);
        assert_eq!(priority_of(&["x", "hook", "background"]), b);
        assert_eq!(
            priority_of(&["x", "hook", "prelaunch", "--timeout", "5"]),
            b
        );
        assert_eq!(
            priority_of(&["x", "hook", "status"]),
            Some(Priority::Normal)
        );
        assert_eq!(
            priority_of(&["x", "apply", "--all", "--if-stale"]),
            Some(Priority::Normal)
        );
        assert_eq!(
            priority_of(&["x", "extract-worker", "--p4k", "a", "--out", "b"]),
            None
        );
    }
}

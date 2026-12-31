//! The plugin manifest and its strict parser (spec section 2).
//!
//! One TOML text per plugin. Parsing is strict: an unknown key or table is an error, and every
//! error names the key it is about, so a typo fails a test and not a user's session. The same
//! parser reads a built-in's embedded `plugin.toml` at start-up and in the graph test.
//!
//! Rules that need the whole set of plugins (unique ids, known dependencies, cycles, one owner
//! per family, built-in-only keys) are checked by the host's registry, not here.

use std::fmt;

use starorg_signals::{Family, Selector, SelectorError, Source, Sources};
use toml::{Table, Value};

mod links;
mod values;

pub use links::{
    LinkDecl, LinkParam, LinkParamKind, MAX_LINK_CHOICES, MAX_LINK_LABEL, MAX_LINK_NAME,
    MAX_LINK_NUMBER, MAX_LINK_PARAMS, MAX_LINK_TEXT, MAX_LINKS, MAX_OPENS, OPEN_SCREENS, OpenDecl,
    OpenTarget, plain_label, valid_link_name,
};
pub use values::{
    MAX_VALUE_CHARS, MAX_VALUE_KEY, MAX_VALUE_KEYS, MAX_VALUE_NAME, ValueDecl, ValueKind,
    valid_value_name,
};

use crate::API_MAJOR;
use crate::id::{PluginId, Version};

/// Longest `name`, in characters.
pub const MAX_NAME_CHARS: usize = 40;
/// The largest `storage` a manifest may ask for: the host reads a storage file only up to
/// this size, so a larger cap would let the file grow until it could not be read.
pub const MAX_STORAGE: u64 = 16 * 1024 * 1024;
/// The largest database a plugin may ask for (`data`, plugin-sandbox spec 22.9.2), in bytes.
pub const MAX_DATA: u64 = 10 << 30;
/// Highest schema number of that database: the file keeps it in 31 bits.
pub const MAX_DATA_SCHEMA: u32 = i32::MAX as u32;
/// Most live values of its own a plugin may declare (`values`, spec 22.11).
pub const MAX_VALUES: u32 = 32;
/// The most memory a plugin may ask for (`memory`, spec 22.12), in bytes.
pub const MAX_PLUGIN_MEMORY: u64 = 64 << 20;
/// Most `net` entries. A grant list holds [`crate::wasm::MAX_GRANTS`] strings, one for each of
/// these and at most 16 for everything else a sandboxed plugin can ask for.
pub const MAX_NET: usize = 48;
/// Longest path prefix of a `net` entry, in bytes, both slashes included.
pub const MAX_NET_PREFIX: usize = 128;
/// Longest `description`, in characters.
pub const MAX_DESCRIPTION_CHARS: usize = 120;
/// Longest settings field key, in characters.
pub const MAX_SETTING_KEY_CHARS: usize = 32;

/// Which rule a manifest broke. Tests match on it; the text is in [`ManifestError::why`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    /// Not TOML at all.
    Syntax,
    /// A key or table this API does not know.
    UnknownKey,
    /// A required key is absent.
    Missing,
    /// A value of the wrong TOML type.
    Type,
    Id,
    Name,
    Description,
    Version,
    Api,
    Kind,
    /// `source` or `panel`: names reserved for a later API.
    KindReserved,
    MinApp,
    Depends,
    /// `holds = true` with no `requires`.
    HoldsWithoutRequires,
    Signals,
    /// `kind = ["device"]` with `signals`.
    DeviceSignals,
    SignalSources,
    Net,
    Storage,
    Hid,
    Publish,
    Frames,
    Trusted,
    Settings,
    Provides,
    /// `party` is neither `"first"` nor `"third"`.
    Party,
    /// `shared` names a value outside `frame`, `signals`, `session`, `help`, twice, or none.
    Shared,
    /// `user_origin` names a value outside `ws`, `auth`, twice, or none.
    UserOrigin,
    /// `secrets` names a value outside `token`, `door`, twice, or none.
    Secrets,
    /// `log` is none of `events`, `redacted`, `raw`.
    Log,
    /// `data` is no size of at most [`MAX_DATA`], or `data_schema` is out of range or alone.
    Data,
    /// `values` is not a count of 1 to [`MAX_VALUES`], or a `[values.<name>]` table breaks a rule
    /// or is not counted by it.
    Values,
    /// `content` names a value outside `looks`, `panels`, `mfds`, twice, or none.
    Content,
    /// `memory` is no size of at most [`MAX_PLUGIN_MEMORY`].
    Memory,
    /// A `[sign_in]` table without the capability, beside `user_origin`, to a host or path that
    /// `net` does not hold, or with a value outside its grammar.
    SignIn,
    /// A `[links.<name>]` table without the capability, too many, or one that breaks a rule.
    Links,
    /// The same for an `[opens.<name>]` table.
    Opens,
}

impl Rule {
    pub const ALL: [Rule; 37] = [
        Rule::Syntax,
        Rule::UnknownKey,
        Rule::Missing,
        Rule::Type,
        Rule::Id,
        Rule::Name,
        Rule::Description,
        Rule::Version,
        Rule::Api,
        Rule::Kind,
        Rule::KindReserved,
        Rule::MinApp,
        Rule::Depends,
        Rule::HoldsWithoutRequires,
        Rule::Signals,
        Rule::DeviceSignals,
        Rule::SignalSources,
        Rule::Net,
        Rule::Storage,
        Rule::Hid,
        Rule::Publish,
        Rule::Frames,
        Rule::Trusted,
        Rule::Settings,
        Rule::Provides,
        Rule::Party,
        Rule::Shared,
        Rule::UserOrigin,
        Rule::Secrets,
        Rule::Log,
        Rule::Data,
        Rule::Values,
        Rule::Content,
        Rule::Memory,
        Rule::SignIn,
        Rule::Links,
        Rule::Opens,
    ];
}

/// Why a manifest was refused. `key` is the dotted path of the key (`capabilities.net`,
/// `settings.brightness.default`); empty only for a TOML syntax error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestError {
    pub key: String,
    pub rule: Rule,
    pub why: String,
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.key.is_empty() {
            write!(f, "{}", self.why)
        } else {
            write!(f, "{}: {}", self.key, self.why)
        }
    }
}

impl std::error::Error for ManifestError {}

fn err(key: impl Into<String>, rule: Rule, why: impl Into<String>) -> ManifestError {
    ManifestError {
        key: key.into(),
        rule,
        why: why.into(),
    }
}

/// What a plugin is. A plugin has one or more kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PluginKind {
    /// Fills signals.
    Provider,
    /// Takes signals out of the app.
    Sink,
    /// Drives a device; gets output values from the binding engine, never signals.
    Device,
    /// Serves a local client.
    Server,
}

impl PluginKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            PluginKind::Provider => "provider",
            PluginKind::Sink => "sink",
            PluginKind::Device => "device",
            PluginKind::Server => "server",
        }
    }

    fn parse(text: &str) -> Option<PluginKind> {
        Some(match text {
            "provider" => PluginKind::Provider,
            "sink" => PluginKind::Sink,
            "device" => PluginKind::Device,
            "server" => PluginKind::Server,
            _ => return None,
        })
    }
}

/// Whose service or hardware a plugin works with (`party`), so the Plugins list can show the
/// app's own apart from integrations with others.
///
/// - `First`: StarOrg's own: it uses only the game's files, this PC, or StarOrg's own services.
/// - `Third`: it works with a service or a hardware maker StarOrg does not run.
///
/// A manifest only states it; the host decides what is shown
/// (`starorg_plugin_host::PluginStatus::party`): a plugin that is not built in is always
/// `Third`, whatever its manifest says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Party {
    First,
    Third,
}

impl Party {
    pub const fn as_str(self) -> &'static str {
        match self {
            Party::First => "first",
            Party::Third => "third",
        }
    }

    fn parse(text: &str) -> Option<Party> {
        Some(match text {
            "first" => Party::First,
            "third" => Party::Third,
            _ => return None,
        })
    }
}

/// Kind names kept for a later API and refused in api `"1"`.
pub const RESERVED_KINDS: [&str; 2] = ["source", "panel"];

/// A frame class a built-in reads (`frames`). Mirrors the signal crate's frame classes by
/// name only: this crate never reaches a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FrameName {
    Raw,
    BridgeV1,
}

impl FrameName {
    pub const fn as_str(self) -> &'static str {
        match self {
            FrameName::Raw => "raw",
            FrameName::BridgeV1 => "bridge-v1",
        }
    }

    fn parse(text: &str) -> Option<FrameName> {
        Some(match text {
            "raw" => FrameName::Raw,
            "bridge-v1" => FrameName::BridgeV1,
            _ => return None,
        })
    }
}

/// A built-in-only capability (`trusted`). For a built-in this is a declaration: the code is
/// compiled in and reviewed. The same names are refused for anything loaded later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Trusted {
    /// Reads the game install folder.
    Install,
    /// Adds and removes its own line in `USER.cfg`.
    UserCfg,
    /// Writes a channel's `user/` folder and `USER.cfg`: a restore the player confirmed.
    UserFolder,
    /// Writes into the one folder the player picked with the system's dialog. The path never
    /// comes from the plugin.
    PickFolder,
    /// Reads `Game.log` and `logbackups/`.
    GameLog,
    /// Reads the schema from `StarCitizen.exe`.
    GameExe,
    /// Connects to the game's loopback service.
    GamePort,
    /// Reads and writes the app's data folders.
    AppData,
    /// Asks the app's game data queries.
    GameData,
    /// Opens a server on `127.0.0.1`.
    ListenLoopback,
    /// Calls the host's action service.
    Press,
    /// Calls typed first-party service traits.
    Services,
    /// Connects to the one host the user typed in the plugin's own settings. `net` lists exact
    /// hosts and cannot say this; a plugin that is not built in stays with `net`.
    NetUserAddress,
}

impl Trusted {
    pub const ALL: [Trusted; 13] = [
        Trusted::Install,
        Trusted::UserCfg,
        Trusted::UserFolder,
        Trusted::PickFolder,
        Trusted::GameLog,
        Trusted::GameExe,
        Trusted::GamePort,
        Trusted::AppData,
        Trusted::GameData,
        Trusted::ListenLoopback,
        Trusted::Press,
        Trusted::Services,
        Trusted::NetUserAddress,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Trusted::Install => "install",
            Trusted::UserCfg => "user-cfg",
            Trusted::UserFolder => "user-folder",
            Trusted::PickFolder => "pick-folder",
            Trusted::GameLog => "game-log",
            Trusted::GameExe => "game-exe",
            Trusted::GamePort => "game-port",
            Trusted::AppData => "app-data",
            Trusted::GameData => "game-data",
            Trusted::ListenLoopback => "listen-loopback",
            Trusted::Press => "press",
            Trusted::Services => "services",
            Trusted::NetUserAddress => "net-user-address",
        }
    }

    fn parse(text: &str) -> Option<Trusted> {
        Trusted::ALL.into_iter().find(|t| t.as_str() == text)
    }
}

/// What a sandboxed plugin is handed of the player's data (`shared`, plugin-sandbox spec
/// section 5), each filtered by the user's groups. A different capability from
/// `frames = ["raw"]` on purpose: no grant reaches the raw frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SharedGrant {
    Frame,
    Signals,
    Session,
    Help,
}

impl SharedGrant {
    pub const ALL: [SharedGrant; 4] = [
        SharedGrant::Frame,
        SharedGrant::Signals,
        SharedGrant::Session,
        SharedGrant::Help,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            SharedGrant::Frame => "frame",
            SharedGrant::Signals => "signals",
            SharedGrant::Session => "session",
            SharedGrant::Help => "help",
        }
    }

    fn parse(text: &str) -> Option<SharedGrant> {
        SharedGrant::ALL.into_iter().find(|g| g.as_str() == text)
    }
}

/// What a sandboxed plugin may ask of the one address the user typed into the host's own field
/// (`user_origin`, plugin-sandbox spec sections 5, 6 and 9). The plugin never names a host,
/// a port or a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UserOriginGrant {
    /// The WebSocket on `/ws`.
    Ws,
    /// The sign-in POSTs on the fixed `/auth/` paths.
    Auth,
}

impl UserOriginGrant {
    pub const ALL: [UserOriginGrant; 2] = [UserOriginGrant::Ws, UserOriginGrant::Auth];

    pub const fn as_str(self) -> &'static str {
        match self {
            UserOriginGrant::Ws => "ws",
            UserOriginGrant::Auth => "auth",
        }
    }

    fn parse(text: &str) -> Option<UserOriginGrant> {
        UserOriginGrant::ALL
            .into_iter()
            .find(|g| g.as_str() == text)
    }
}

/// A secret the host keeps for a sandboxed plugin, per plugin and address (`secrets`,
/// plugin-sandbox spec section 5). The plugin may write only the token; the door is the host's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SecretGrant {
    Token,
    Door,
}

impl SecretGrant {
    pub const ALL: [SecretGrant; 2] = [SecretGrant::Token, SecretGrant::Door];

    pub const fn as_str(self) -> &'static str {
        match self {
            SecretGrant::Token => "token",
            SecretGrant::Door => "door",
        }
    }

    fn parse(text: &str) -> Option<SecretGrant> {
        SecretGrant::ALL.into_iter().find(|g| g.as_str() == text)
    }
}

/// How much of `Game.log` a sandboxed plugin gets (`log`, plugin-sandbox spec section 22.4.1).
/// Ordered: a higher level holds the lower ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LogGrant {
    /// What the reader makes of the lines: kinds and typed fields, no text.
    Events,
    /// And the lines without what the host recognises as sign-in data, addresses, account ids
    /// and paths. Names of players stay in.
    Redacted,
    /// And the lines as they are written.
    Raw,
}

impl LogGrant {
    pub const ALL: [LogGrant; 3] = [LogGrant::Events, LogGrant::Redacted, LogGrant::Raw];

    pub const fn as_str(self) -> &'static str {
        match self {
            LogGrant::Events => "events",
            LogGrant::Redacted => "redacted",
            LogGrant::Raw => "raw",
        }
    }

    pub fn parse(text: &str) -> Option<LogGrant> {
        LogGrant::ALL.into_iter().find(|g| g.as_str() == text)
    }
}

/// A kind of cockpit content a plugin package brings (`content`, plugin-sandbox spec 22.10):
/// documents the designer reads as it reads a content pack's. Ordered as the host writes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ContentGrant {
    /// Themes.
    Looks,
    /// Widgets.
    Panels,
    /// Layouts.
    Mfds,
    /// Overlay designs: templates the player copies, never shown by themselves.
    Overlays,
}

impl ContentGrant {
    pub const ALL: [ContentGrant; 4] = [
        ContentGrant::Looks,
        ContentGrant::Panels,
        ContentGrant::Mfds,
        ContentGrant::Overlays,
    ];

    /// The name in the manifest, which is also the folder below `content/`.
    pub const fn as_str(self) -> &'static str {
        match self {
            ContentGrant::Looks => "looks",
            ContentGrant::Panels => "panels",
            ContentGrant::Mfds => "mfds",
            ContentGrant::Overlays => "overlays",
        }
    }

    pub fn parse(text: &str) -> Option<ContentGrant> {
        ContentGrant::ALL.into_iter().find(|g| g.as_str() == text)
    }
}

/// One `hid` entry (shape owned by v2-devices-and-bindings.md).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HidEntry {
    pub vendor: u16,
    pub usage_page: u16,
    pub feature_reports: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Depends {
    /// Cannot run without these.
    pub requires: Vec<PluginId>,
    /// Used when running, never waited for.
    pub optional: Vec<PluginId>,
    /// Keeps each `requires` plugin's stream running while this plugin runs.
    pub holds: bool,
}

/// The path the browser comes back to on this PC when `[sign_in]` names none.
pub const DEFAULT_CALLBACK: &str = "/cb";
/// The longest one, with its '/'.
pub const MAX_CALLBACK: usize = 64;

/// How the code is sent for the token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenBody {
    /// `application/x-www-form-urlencoded`.
    Form,
    Json,
}

impl TokenBody {
    pub const ALL: [TokenBody; 2] = [TokenBody::Form, TokenBody::Json];

    pub const fn as_str(self) -> &'static str {
        match self {
            TokenBody::Form => "form",
            TokenBody::Json => "json",
        }
    }

    fn parse(text: &str) -> Option<TokenBody> {
        TokenBody::ALL.into_iter().find(|b| b.as_str() == text)
    }
}

/// `[sign_in]`: where a plugin without `user_origin` signs in (plugin-sandbox spec 22.15.8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignIn {
    /// One of the hosts in `capabilities.net`.
    pub host: String,
    /// Opened in the browser. Under a `net` entry of the host, as is `token`.
    pub login: String,
    /// Where the code is traded.
    pub token: String,
    /// The path on this PC the browser comes back to.
    pub callback: String,
    pub token_body: TokenBody,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capabilities {
    /// Signal patterns to read, as written (`control.*`, `identity.shard`).
    pub signals: Vec<String>,
    /// Sources this plugin accepts values from. Default: the game only.
    pub signal_sources: Sources,
    /// Host names, each with or without a path prefix (`host/prefix/`). Empty: no network.
    pub net: Vec<String>,
    /// Bytes of its own key-value space. `None`: none.
    pub storage: Option<u64>,
    /// May raise input events (P4).
    pub actions: bool,
    pub hid: Vec<HidEntry>,
    /// Signal families this plugin fills. Built-in only.
    pub publish: Vec<Family>,
    /// Frame classes this plugin reads. Built-in only.
    pub frames: Vec<FrameName>,
    /// Built-in only.
    pub trusted: Vec<Trusted>,
    /// Reads pictures of the game window (`screen = true`), for the mining scanner and refinery
    /// screens (threat model T19). Parsed so a manifest that asks is refused by name: the host
    /// never grants it to a third-party plugin, and grants it to no plugin in this version.
    pub screen: bool,
    /// Filtered player data handed to a sandboxed plugin. First-party only (plugin-sandbox spec
    /// section 5, rule 1); empty: none.
    pub shared: Vec<SharedGrant>,
    /// Uses of the address the user typed in the host's field. First-party only; empty: none.
    pub user_origin: Vec<UserOriginGrant>,
    /// May open the browser sign-in with its loopback callback, on a click: at the address the
    /// user typed, or at the named host of the manifest's `[sign_in]` table.
    pub sign_in: bool,
    /// Secrets the host keeps for it. First-party only; empty: none.
    pub secrets: Vec<SecretGrant>,
    /// May hand the host a team to draw. First-party only.
    pub team: bool,
    /// How much of `Game.log` it gets. First-party only; `None`: nothing.
    pub log: Option<LogGrant>,
    /// The size its own database would like, in bytes; the limit in force is the user's.
    /// First-party only; `None`: no database.
    pub data: Option<u64>,
    /// The highest schema number of that database this package knows.
    pub data_schema: u32,
    /// How many live values of its own it declares. First-party only; `None`: none.
    pub values: Option<u32>,
    /// The kinds of cockpit content the package brings, sorted. First-party only.
    pub content: Vec<ContentGrant>,
    /// The memory it would like, in bytes; `None`: the default. First-party only.
    pub memory: Option<u64>,
    /// Takes the links of its `[links.<name>]` tables, after the user's yes to each.
    pub links: bool,
    /// Has the buttons of its `[opens.<name>]` tables on its page.
    pub opens: bool,
    selector: Selector,
}

impl Default for Capabilities {
    fn default() -> Self {
        Capabilities {
            signals: Vec::new(),
            signal_sources: Sources::GAME,
            net: Vec::new(),
            storage: None,
            actions: false,
            hid: Vec::new(),
            publish: Vec::new(),
            frames: Vec::new(),
            trusted: Vec::new(),
            screen: false,
            shared: Vec::new(),
            user_origin: Vec::new(),
            sign_in: false,
            secrets: Vec::new(),
            team: false,
            log: None,
            data: None,
            data_schema: 1,
            values: None,
            content: Vec::new(),
            memory: None,
            links: false,
            opens: false,
            selector: Selector::of(Vec::new()),
        }
    }
}

impl Capabilities {
    /// Every catalogue signal `signals` names: wildcards expanded, identity signals only where
    /// named one by one.
    pub fn selector(&self) -> &Selector {
        &self.selector
    }

    /// Cockpit content, with or without buttons on its page (`opens`), and nothing else: the one
    /// kind of package that has no code (plugin-sandbox spec 22.10). The app opens a button's
    /// address itself; a link (`links`) needs code that takes it.
    pub fn is_content_only(&self) -> bool {
        !self.content.is_empty()
            && *self
                == Capabilities {
                    content: self.content.clone(),
                    opens: self.opens,
                    ..Capabilities::default()
                }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingType {
    Bool,
    Int,
    String,
    Enum,
    /// A TCP port, 1 to 65535.
    Port,
}

impl SettingType {
    pub const fn as_str(self) -> &'static str {
        match self {
            SettingType::Bool => "bool",
            SettingType::Int => "int",
            SettingType::String => "string",
            SettingType::Enum => "enum",
            SettingType::Port => "port",
        }
    }

    fn parse(text: &str) -> Option<SettingType> {
        Some(match text {
            "bool" => SettingType::Bool,
            "int" => SettingType::Int,
            "string" => SettingType::String,
            "enum" => SettingType::Enum,
            "port" => SettingType::Port,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingValue {
    Bool(bool),
    Int(i64),
    String(String),
}

/// One declared settings field. The form renderer comes in P3; P2 parses and checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingField {
    pub key: String,
    pub ty: SettingType,
    pub label: String,
    pub help: Option<String>,
    pub default: SettingValue,
    pub min: Option<i64>,
    pub max: Option<i64>,
    /// Enum only.
    pub options: Vec<String>,
}

/// A parsed, checked manifest.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub id: PluginId,
    pub name: String,
    pub description: String,
    pub version: Version,
    /// Always [`API_MAJOR`] once parsed.
    pub api: String,
    pub kinds: Vec<PluginKind>,
    pub experimental: bool,
    /// The switch is never saved: the plugin starts off at every app start.
    pub session_only: bool,
    pub min_app: Option<Version>,
    /// `[plugin] party`, when the manifest states it.
    pub party: Option<Party>,
    pub depends: Depends,
    pub capabilities: Capabilities,
    /// In key order.
    pub settings: Vec<SettingField>,
    /// The live values it declares, in name order. Empty in the app's own manifest, whose
    /// `capabilities.values` is a ceiling.
    pub values: Vec<ValueDecl>,
    /// Where it signs in, when that is a host it names. `None`: the address the user typed, or
    /// nowhere.
    pub sign_in: Option<SignIn>,
    /// The links it takes, in name order.
    pub links: Vec<LinkDecl>,
    /// The buttons on its page, in name order. In the app's own manifest: the addresses a package
    /// may name.
    pub opens: Vec<OpenDecl>,
}

impl Manifest {
    /// Parses and checks one manifest text against every rule of spec section 2 that a single
    /// manifest can break. Stops at the first problem.
    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        let doc: Table = text
            .parse()
            .map_err(|e: toml::de::Error| err("", Rule::Syntax, e.message().to_string()))?;
        allow_keys(
            &doc,
            "",
            &[
                "plugin",
                "depends",
                "capabilities",
                "settings",
                "provides",
                "values",
                "sign_in",
                "links",
                "opens",
            ],
        )?;

        let plugin = table(&doc, "", "plugin")?
            .ok_or_else(|| err("plugin", Rule::Missing, "the [plugin] table is required"))?;
        allow_keys(
            plugin,
            "plugin",
            &[
                "id",
                "name",
                "description",
                "version",
                "api",
                "kind",
                "experimental",
                "session_only",
                "min_app",
                "party",
            ],
        )?;

        let id_text = required_str(plugin, "plugin", "id")?;
        let id = PluginId::parse(id_text).map_err(|why| err("plugin.id", Rule::Id, why))?;

        let name = required_str(plugin, "plugin", "name")?;
        check_line(name, "plugin.name", Rule::Name, MAX_NAME_CHARS)?;

        let description = required_str(plugin, "plugin", "description")?;
        check_line(
            description,
            "plugin.description",
            Rule::Description,
            MAX_DESCRIPTION_CHARS,
        )?;

        let version = Version::parse(required_str(plugin, "plugin", "version")?)
            .map_err(|why| err("plugin.version", Rule::Version, why))?;

        let api = required_str(plugin, "plugin", "api")?;
        if api != API_MAJOR {
            return Err(err(
                "plugin.api",
                Rule::Api,
                format!("this app runs plugin API {API_MAJOR:?}, not {api:?}"),
            ));
        }

        let kinds = parse_kinds(plugin)?;
        let experimental = opt_bool(plugin, "plugin", "experimental")?.unwrap_or(false);
        let session_only = opt_bool(plugin, "plugin", "session_only")?.unwrap_or(false);
        let min_app = match opt_str(plugin, "plugin", "min_app")? {
            Some(text) => {
                Some(Version::parse(text).map_err(|why| err("plugin.min_app", Rule::MinApp, why))?)
            }
            None => None,
        };
        let party = match opt_str(plugin, "plugin", "party")? {
            Some(text) => Some(Party::parse(text).ok_or_else(|| {
                err(
                    "plugin.party",
                    Rule::Party,
                    format!("{text:?}: give \"first\" or \"third\""),
                )
            })?),
            None => None,
        };

        let depends = parse_depends(table(&doc, "", "depends")?, &id)?;
        let capabilities = parse_capabilities(table(&doc, "", "capabilities")?)?;
        if kinds.contains(&PluginKind::Device) && !capabilities.signals.is_empty() {
            return Err(err(
                "capabilities.signals",
                Rule::DeviceSignals,
                "a device plugin gets no signals: the binding engine feeds it output values",
            ));
        }
        let settings = parse_settings(table(&doc, "", "settings")?)?;
        let values = values::parse(table(&doc, "", "values")?, capabilities.values)?;

        let sign_in = parse_sign_in(table(&doc, "", "sign_in")?, &capabilities)?;
        let links = links::parse_links(&doc, text, capabilities.links)?;
        let opens = links::parse_opens(&doc, capabilities.opens)?;

        if let Some(provides) = table(&doc, "", "provides")?
            && let Some(key) = provides.keys().next()
        {
            return Err(err(
                format!("provides.{key}"),
                Rule::Provides,
                format!("[provides] is reserved and must be empty in plugin API {API_MAJOR:?}"),
            ));
        }

        Ok(Manifest {
            id,
            name: name.to_string(),
            description: description.to_string(),
            version,
            api: api.to_string(),
            kinds,
            experimental,
            session_only,
            min_app,
            party,
            depends,
            capabilities,
            settings,
            values,
            sign_in,
            links,
            opens,
        })
    }

    /// False when `min_app` names a newer app than `app`.
    pub fn fits_app(&self, app: Version) -> bool {
        self.min_app.is_none_or(|min| min <= app)
    }

    /// Best effort: the `[plugin] id` string of a text that may not parse, for naming a
    /// broken manifest in an error list.
    pub fn id_hint(text: &str) -> Option<String> {
        let doc: Table = text.parse().ok()?;
        Some(doc.get("plugin")?.get("id")?.as_str()?.to_string())
    }
}

fn path(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        key.to_string()
    } else {
        format!("{parent}.{key}")
    }
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::String(_) => "a string",
        Value::Integer(_) => "an integer",
        Value::Float(_) => "a float",
        Value::Boolean(_) => "a boolean",
        Value::Datetime(_) => "a date",
        Value::Array(_) => "an array",
        Value::Table(_) => "a table",
    }
}

fn wrong_type(key: String, want: &str, got: &Value) -> ManifestError {
    err(
        key,
        Rule::Type,
        format!("must be {want}, not {}", type_name(got)),
    )
}

fn allow_keys(t: &Table, at: &str, known: &[&str]) -> Result<(), ManifestError> {
    match t.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(err(
            path(at, k),
            Rule::UnknownKey,
            "unknown key: this plugin API does not have it",
        )),
        None => Ok(()),
    }
}

fn table<'a>(t: &'a Table, at: &str, key: &str) -> Result<Option<&'a Table>, ManifestError> {
    match t.get(key) {
        None => Ok(None),
        Some(Value::Table(inner)) => Ok(Some(inner)),
        Some(other) => Err(wrong_type(path(at, key), "a table", other)),
    }
}

fn opt_str<'a>(t: &'a Table, at: &str, key: &str) -> Result<Option<&'a str>, ManifestError> {
    match t.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(other) => Err(wrong_type(path(at, key), "a string", other)),
    }
}

fn required_str<'a>(t: &'a Table, at: &str, key: &str) -> Result<&'a str, ManifestError> {
    opt_str(t, at, key)?.ok_or_else(|| err(path(at, key), Rule::Missing, "this key is required"))
}

fn opt_bool(t: &Table, at: &str, key: &str) -> Result<Option<bool>, ManifestError> {
    match t.get(key) {
        None => Ok(None),
        Some(Value::Boolean(b)) => Ok(Some(*b)),
        Some(other) => Err(wrong_type(path(at, key), "true or false", other)),
    }
}

fn opt_array<'a>(t: &'a Table, at: &str, key: &str) -> Result<Option<&'a [Value]>, ManifestError> {
    match t.get(key) {
        None => Ok(None),
        Some(Value::Array(a)) => Ok(Some(a)),
        Some(other) => Err(wrong_type(path(at, key), "an array", other)),
    }
}

/// An array of strings; `rule` is used for a duplicate.
fn str_list<'a>(
    t: &'a Table,
    at: &str,
    key: &str,
    rule: Rule,
) -> Result<Option<Vec<&'a str>>, ManifestError> {
    let Some(items) = opt_array(t, at, key)? else {
        return Ok(None);
    };
    let mut out: Vec<&str> = Vec::with_capacity(items.len());
    for item in items {
        let Value::String(s) = item else {
            return Err(wrong_type(path(at, key), "an array of strings", item));
        };
        if out.contains(&s.as_str()) {
            return Err(err(path(at, key), rule, format!("{s:?} is listed twice")));
        }
        out.push(s);
    }
    Ok(Some(out))
}

/// One line of text: not empty, no leading or trailing space, no control character, at most
/// `max` characters.
fn check_line(text: &str, key: &str, rule: Rule, max: usize) -> Result<(), ManifestError> {
    if text.trim().is_empty() {
        return Err(err(key, rule, "cannot be empty"));
    }
    if text.trim() != text {
        return Err(err(key, rule, "has a leading or trailing space"));
    }
    if text.chars().any(char::is_control) {
        return Err(err(
            key,
            rule,
            "must be one line, with no control characters",
        ));
    }
    let n = text.chars().count();
    if n > max {
        return Err(err(key, rule, format!("is {n} characters; at most {max}")));
    }
    Ok(())
}

fn parse_kinds(plugin: &Table) -> Result<Vec<PluginKind>, ManifestError> {
    let names = str_list(plugin, "plugin", "kind", Rule::Kind)?
        .ok_or_else(|| err("plugin.kind", Rule::Missing, "this key is required"))?;
    if names.is_empty() {
        return Err(err("plugin.kind", Rule::Kind, "needs at least one kind"));
    }
    let mut kinds = Vec::with_capacity(names.len());
    for name in names {
        if RESERVED_KINDS.contains(&name) {
            return Err(err(
                "plugin.kind",
                Rule::KindReserved,
                format!("{name:?} is reserved for a later plugin API and refused in {API_MAJOR:?}"),
            ));
        }
        let kind = PluginKind::parse(name).ok_or_else(|| {
            err(
                "plugin.kind",
                Rule::Kind,
                format!("{name:?} is not a kind: provider, sink, device or server"),
            )
        })?;
        kinds.push(kind);
    }
    Ok(kinds)
}

fn dep_list(t: &Table, key: &str, own: &PluginId) -> Result<Vec<PluginId>, ManifestError> {
    let at = path("depends", key);
    let Some(items) = opt_array(t, "depends", key)? else {
        return Ok(Vec::new());
    };
    let mut out: Vec<PluginId> = Vec::with_capacity(items.len());
    for item in items {
        let s = match item {
            Value::String(s) => s,
            Value::Table(_) => {
                return Err(err(
                    at,
                    Rule::Depends,
                    format!(
                        "a table entry is for a later plugin API; {API_MAJOR:?} takes plugin ids only"
                    ),
                ));
            }
            other => return Err(wrong_type(at, "an array of plugin ids", other)),
        };
        let id = PluginId::parse(s).map_err(|why| err(at.clone(), Rule::Depends, why))?;
        if &id == own {
            return Err(err(at, Rule::Depends, "a plugin cannot depend on itself"));
        }
        if out.contains(&id) {
            return Err(err(at, Rule::Depends, format!("{s:?} is listed twice")));
        }
        out.push(id);
    }
    Ok(out)
}

fn parse_depends(t: Option<&Table>, own: &PluginId) -> Result<Depends, ManifestError> {
    let Some(t) = t else {
        return Ok(Depends::default());
    };
    allow_keys(t, "depends", &["requires", "optional", "holds"])?;
    let requires = dep_list(t, "requires", own)?;
    let optional = dep_list(t, "optional", own)?;
    if let Some(both) = requires.iter().find(|id| optional.contains(id)) {
        return Err(err(
            "depends.optional",
            Rule::Depends,
            format!("{both} is in both requires and optional"),
        ));
    }
    let holds = opt_bool(t, "depends", "holds")?.unwrap_or(false);
    if holds && requires.is_empty() {
        return Err(err(
            "depends.holds",
            Rule::HoldsWithoutRequires,
            "holds = true needs a plugin in requires: a hold is on a required provider",
        ));
    }
    Ok(Depends {
        requires,
        optional,
        holds,
    })
}

fn parse_capabilities(t: Option<&Table>) -> Result<Capabilities, ManifestError> {
    let Some(t) = t else {
        return Ok(Capabilities::default());
    };
    const AT: &str = "capabilities";
    allow_keys(
        t,
        AT,
        &[
            "signals",
            "signal_sources",
            "net",
            "storage",
            "actions",
            "hid",
            "publish",
            "frames",
            "trusted",
            "screen",
            "shared",
            "user_origin",
            "sign_in",
            "secrets",
            "team",
            "log",
            "data",
            "data_schema",
            "values",
            "content",
            "memory",
            "links",
            "opens",
        ],
    )?;

    let signals = str_list(t, AT, "signals", Rule::Signals)?.unwrap_or_default();
    for pattern in &signals {
        check_signal_pattern(pattern)?;
    }
    let selector = Selector::parse(&signals).map_err(|e| {
        // Each pattern passed above; a failure here would be a bug, reported as the rule.
        err("capabilities.signals", Rule::Signals, e.to_string())
    })?;

    let signal_sources = match str_list(t, AT, "signal_sources", Rule::SignalSources)? {
        None => Sources::GAME,
        Some(names) => {
            let mut sources: Option<Sources> = None;
            for name in names {
                let source = match name {
                    "game" => Source::Game,
                    "replay" => Source::Replay,
                    "mock" => Source::Mock,
                    other => {
                        return Err(err(
                            "capabilities.signal_sources",
                            Rule::SignalSources,
                            format!("{other:?} is not a source: game, replay or mock"),
                        ));
                    }
                };
                sources = Some(match sources {
                    None => Sources::only(source),
                    Some(s) => s.with(source),
                });
            }
            sources.ok_or_else(|| {
                err(
                    "capabilities.signal_sources",
                    Rule::SignalSources,
                    "cannot be empty; leave the key out for the default, game only",
                )
            })?
        }
    };

    let net = str_list(t, AT, "net", Rule::Net)?.unwrap_or_default();
    if net.len() > MAX_NET {
        return Err(err(
            "capabilities.net",
            Rule::Net,
            format!("has {} entries; at most {MAX_NET}", net.len()),
        ));
    }
    for entry in &net {
        check_net(entry).map_err(|why| err("capabilities.net", Rule::Net, why))?;
    }

    let storage = opt_size(t, "storage", Rule::Storage, MAX_STORAGE)?;

    let actions = opt_bool(t, AT, "actions")?.unwrap_or(false);
    let hid = parse_hid(t)?;

    let mut publish = Vec::new();
    for entry in str_list(t, AT, "publish", Rule::Publish)?.unwrap_or_default() {
        let family = entry
            .strip_suffix(".*")
            .and_then(|stem| Family::ALL.into_iter().find(|f| f.prefix() == stem))
            .ok_or_else(|| {
                err(
                    "capabilities.publish",
                    Rule::Publish,
                    format!(
                        "{entry:?} is not a whole signal family: one of control.*, ship.*, \
                         alert.*, mission.*, game.*, identity.*, nav.*, timers.*"
                    ),
                )
            })?;
        publish.push(family);
    }

    let mut frames = Vec::new();
    for name in str_list(t, AT, "frames", Rule::Frames)?.unwrap_or_default() {
        frames.push(FrameName::parse(name).ok_or_else(|| {
            err(
                "capabilities.frames",
                Rule::Frames,
                format!("{name:?} is not a frame class: raw or bridge-v1"),
            )
        })?);
    }

    let mut trusted = Vec::new();
    for name in str_list(t, AT, "trusted", Rule::Trusted)?.unwrap_or_default() {
        trusted.push(Trusted::parse(name).ok_or_else(|| {
            err(
                "capabilities.trusted",
                Rule::Trusted,
                format!("{name:?} is not a trusted capability name"),
            )
        })?);
    }

    let screen = opt_bool(t, AT, "screen")?.unwrap_or(false);
    let shared = closed_list(
        t,
        "shared",
        Rule::Shared,
        SharedGrant::parse,
        "frame, signals, session or help",
    )?;
    let user_origin = closed_list(
        t,
        "user_origin",
        Rule::UserOrigin,
        UserOriginGrant::parse,
        "ws or auth",
    )?;
    let sign_in = opt_bool(t, AT, "sign_in")?.unwrap_or(false);
    let secrets = closed_list(
        t,
        "secrets",
        Rule::Secrets,
        SecretGrant::parse,
        "token or door",
    )?;
    let team = opt_bool(t, AT, "team")?.unwrap_or(false);
    let log = match t.get("log") {
        None => None,
        Some(Value::String(s)) => Some(LogGrant::parse(s).ok_or_else(|| {
            err(
                "capabilities.log",
                Rule::Log,
                format!("{s:?} is not one of events, redacted or raw"),
            )
        })?),
        Some(other) => {
            return Err(wrong_type(
                "capabilities.log".into(),
                "\"events\", \"redacted\" or \"raw\"",
                other,
            ));
        }
    };

    let data = opt_size(t, "data", Rule::Data, MAX_DATA)?;
    let data_schema = opt_count(t, "data_schema", Rule::Data, MAX_DATA_SCHEMA)?;
    if data.is_none() && data_schema.is_some() {
        return Err(err(
            "capabilities.data_schema",
            Rule::Data,
            "needs `data`: it is the schema number of that database",
        ));
    }
    let values = opt_count(t, "values", Rule::Values, MAX_VALUES)?;
    let mut content = closed_list(
        t,
        "content",
        Rule::Content,
        ContentGrant::parse,
        "looks, panels, mfds or overlays",
    )?;
    content.sort();
    let memory = opt_size(t, "memory", Rule::Memory, MAX_PLUGIN_MEMORY)?;

    Ok(Capabilities {
        signals: signals.into_iter().map(str::to_string).collect(),
        signal_sources,
        net: net.into_iter().map(str::to_string).collect(),
        storage,
        actions,
        hid,
        publish,
        frames,
        trusted,
        screen,
        shared,
        user_origin,
        sign_in,
        secrets,
        team,
        log,
        data,
        data_schema: data_schema.unwrap_or(1),
        values,
        content,
        memory,
        links: opt_bool(t, AT, "links")?.unwrap_or(false),
        opens: opt_bool(t, AT, "opens")?.unwrap_or(false),
        selector,
    })
}

/// A `[capabilities]` size (`"64KiB"`) of at most `max` bytes.
fn opt_size(t: &Table, key: &str, rule: Rule, max: u64) -> Result<Option<u64>, ManifestError> {
    let at = path("capabilities", key);
    match t.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => parse_size(s, max)
            .map(Some)
            .map_err(|why| err(at, rule, why)),
        Some(other) => Err(wrong_type(at, "a size string such as \"64KiB\"", other)),
    }
}

/// A `[capabilities]` whole number of 1 to `max`.
fn opt_count(t: &Table, key: &str, rule: Rule, max: u32) -> Result<Option<u32>, ManifestError> {
    let at = path("capabilities", key);
    match t.get(key) {
        None => Ok(None),
        Some(Value::Integer(n)) => u32::try_from(*n)
            .ok()
            .filter(|n| (1..=max).contains(n))
            .map(Some)
            .ok_or_else(|| err(at, rule, format!("must be 1 to {max}"))),
        Some(other) => Err(wrong_type(at, "a whole number", other)),
    }
}

/// A `[capabilities]` list of names from a closed set. Absent: empty. An unknown name, a
/// name twice and an empty list are refused with `rule` (leave the key out for none).
fn closed_list<T>(
    t: &Table,
    key: &str,
    rule: Rule,
    parse: fn(&str) -> Option<T>,
    names: &str,
) -> Result<Vec<T>, ManifestError> {
    let at = path("capabilities", key);
    let Some(items) = str_list(t, "capabilities", key, rule)? else {
        return Ok(Vec::new());
    };
    if items.is_empty() {
        return Err(err(at, rule, "cannot be empty; leave the key out for none"));
    }
    let mut out = Vec::with_capacity(items.len());
    for name in items {
        out.push(
            parse(name)
                .ok_or_else(|| err(at.clone(), rule, format!("{name:?} is not one of {names}")))?,
        );
    }
    Ok(out)
}

fn check_signal_pattern(pattern: &str) -> Result<(), ManifestError> {
    let key = "capabilities.signals";
    if pattern == "*" {
        return Err(err(
            key,
            Rule::Signals,
            "\"*\" alone is refused: name signal families such as control.*",
        ));
    }
    if pattern == "identity.*" {
        return Err(err(
            key,
            Rule::Signals,
            "a wildcard never covers identity signals: name each one (identity.shard)",
        ));
    }
    match Selector::parse(&[pattern]) {
        Ok(_) => Ok(()),
        Err(SelectorError::Syntax(_)) => Err(err(
            key,
            Rule::Signals,
            format!("{pattern:?} is not a signal pattern (control.* or control.gear)"),
        )),
        Err(SelectorError::Unknown(_)) => Err(err(
            key,
            Rule::Signals,
            format!("{pattern:?} is not a signal of the catalogue"),
        )),
        Err(SelectorError::MatchesNothing(_)) => Err(err(
            key,
            Rule::Signals,
            format!(
                "{pattern:?} matches no signal of the catalogue (identity signals are named one by one)"
            ),
        )),
    }
}

/// The host and the path prefix of a `net` entry, or `None` for one [`Manifest::parse`] would
/// refuse. For the host's check of a stored grant.
pub fn net_entry(entry: &str) -> Option<(&str, Option<&str>)> {
    check_net(entry).ok().map(|()| split_net(entry))
}

fn split_net(entry: &str) -> (&str, Option<&str>) {
    match entry.find('/') {
        Some(at) => (&entry[..at], Some(&entry[at..])),
        None => (entry, None),
    }
}

/// A `net` entry: a host name, or a host name and a path prefix. The prefix (`/in/abc/`) has at
/// least one part and no form a server could fold into another path.
fn check_net(entry: &str) -> Result<(), String> {
    let (host, prefix) = split_net(entry);
    let Some(p) = prefix else {
        return check_host(entry);
    };
    if entry.contains("://") {
        // Said as a host name problem: the text before the first '/' is no host.
        return check_host(entry);
    }
    check_host(host)?;
    let ok = p.len() <= MAX_NET_PREFIX
        && p.len() > 2
        && p.ends_with('/')
        && p.bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'%' | b'?' | b'#' | b'\\' | b'"'))
        && p[1..p.len() - 1]
            .split('/')
            .all(|part| !matches!(part, "" | "."))
        && !p.contains("..");
    if !ok {
        return Err(format!(
            "{entry:?} has a path that is not a prefix: it ends with '/', is at most \
             {MAX_NET_PREFIX} characters of visible ASCII, and has no '%', '?', '#', '\\', '\"', \
             '//' or '..'"
        ));
    }
    Ok(())
}

/// Is `path` on `host` within one of the `net` entries?
fn net_holds(net: &[String], host: &str, path: &str) -> bool {
    net.iter().any(|entry| {
        let (h, prefix) = split_net(entry);
        h == host && prefix.is_none_or(|p| path.starts_with(p))
    })
}

/// A path that means the same to every server and is written into a URL as it stands: visible
/// ASCII without a query, an escape, an empty part or a step up or down.
fn is_plain_path(path: &str) -> bool {
    path.len() <= MAX_NET_PREFIX
        && path.starts_with('/')
        && path
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'%' | b'?' | b'#' | b'\\' | b'"' | b';'))
        && !path.contains("//")
        && !path.split('/').any(|part| matches!(part, "." | ".."))
}

/// The `[sign_in]` table: a sign-in at a host the package names itself.
fn parse_sign_in(t: Option<&Table>, caps: &Capabilities) -> Result<Option<SignIn>, ManifestError> {
    const AT: &str = "sign_in";
    let Some(t) = t else { return Ok(None) };
    allow_keys(t, AT, &["host", "login", "token", "callback", "token_body"])?;
    let bad = |key: &str, why: &str| Err(err(path(AT, key), Rule::SignIn, why));
    if !caps.sign_in {
        return Err(err(AT, Rule::SignIn, "needs capabilities.sign_in = true"));
    }
    if !caps.user_origin.is_empty() {
        return Err(err(
            AT,
            Rule::SignIn,
            "a plugin with user_origin signs in at the address the user enters",
        ));
    }
    let host = required_str(t, AT, "host")?;
    if !caps.net.iter().any(|entry| split_net(entry).0 == host) {
        return bad("host", "is none of the hosts in capabilities.net");
    }
    for key in ["login", "token"] {
        let at = required_str(t, AT, key)?;
        if !is_plain_path(at) {
            return bad(
                key,
                "give a path: '/' first, visible ASCII, no '%', '?', '#', ';', '\\', '\"', '//' or '..'",
            );
        }
        if !net_holds(&caps.net, host, at) {
            return bad(
                key,
                "is not under the path capabilities.net has for the host",
            );
        }
    }
    let callback = opt_str(t, AT, "callback")?.unwrap_or(DEFAULT_CALLBACK);
    if !is_callback(callback) {
        return bad(
            "callback",
            "give '/' and at most 63 characters of visible ASCII without '?' or '#'",
        );
    }
    let Some(token_body) = TokenBody::parse(required_str(t, AT, "token_body")?) else {
        return bad("token_body", "give \"form\" or \"json\"");
    };
    Ok(Some(SignIn {
        host: host.to_string(),
        login: required_str(t, AT, "login")?.to_string(),
        token: required_str(t, AT, "token")?.to_string(),
        callback: callback.to_string(),
        token_body,
    }))
}

fn is_callback(path: &str) -> bool {
    path.len() <= MAX_CALLBACK
        && path.starts_with('/')
        && path
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'?' | b'#'))
}

/// Is `asked` the same `net` entry as `allowed`, or a longer prefix on the same host? Never the
/// bare host or a shorter prefix.
pub fn net_within(asked: &str, allowed: &str) -> bool {
    let ((host, prefix), (allowed_host, allowed_prefix)) = (split_net(asked), split_net(allowed));
    host == allowed_host
        && match (prefix, allowed_prefix) {
            (_, None) => true,
            (None, Some(_)) => false,
            // Both end with '/', so this is a prefix by whole parts.
            (Some(p), Some(a)) => p.starts_with(a),
        }
}

/// A host name for `net`: DNS labels of `a-z`, `0-9` and `-`, no IP literal, no wildcard, no
/// port, scheme or path. Names that always mean this computer (`localhost`, `*.localhost`)
/// are refused here too; the address-class check after resolution is P5's.
fn check_host(host: &str) -> Result<(), String> {
    if host.contains('*') {
        return Err(format!(
            "{host:?}: wildcards are refused; list each host name"
        ));
    }
    if host.parse::<std::net::IpAddr>().is_ok() || host.contains(':') || host.contains('[') {
        return Err(format!(
            "{host:?}: IP addresses are refused; give a host name"
        ));
    }
    if host.len() > 253 {
        return Err(format!("{host:?} is longer than 253 characters"));
    }
    let labels: Vec<&str> = host.split('.').collect();
    let label_ok = |l: &&str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    if !labels.iter().all(label_ok) {
        return Err(format!(
            "{host:?} is not a host name (lower case letters, digits, '-' and dots; no port, \
             scheme or path)"
        ));
    }
    // A numeric last label can be read as an address ("127.1", "0x7f.1"); no real top-level
    // domain starts with a digit.
    if labels
        .last()
        .is_some_and(|l| l.as_bytes()[0].is_ascii_digit())
    {
        return Err(format!("{host:?} reads as an address, not a host name"));
    }
    if host == "localhost" || host.ends_with(".localhost") {
        return Err(format!(
            "{host:?} always means this computer and is refused"
        ));
    }
    Ok(())
}

/// `"64KiB"`: a positive whole number and a unit, `B`, `KiB` or `MiB`; at most `max` bytes.
fn parse_size(text: &str, max: u64) -> Result<u64, String> {
    let bad = || format!("{text:?} is not a size such as \"64KiB\" (units B, KiB, MiB)");
    let split = text.find(|c: char| !c.is_ascii_digit()).ok_or_else(bad)?;
    let (num, unit) = text.split_at(split);
    if num.is_empty() || (num.len() > 1 && num.starts_with('0')) {
        return Err(bad());
    }
    let n: u64 = num.parse().map_err(|_| bad())?;
    let mul: u64 = match unit {
        "B" => 1,
        "KiB" => 1024,
        "MiB" => 1024 * 1024,
        _ => return Err(bad()),
    };
    if n == 0 {
        return Err(format!("{text:?} is zero; leave the key out for none"));
    }
    let bytes = n.checked_mul(mul).ok_or_else(bad)?;
    if bytes > max {
        let most = max >> 20;
        return Err(format!("{text:?} is more than the {most}MiB allowed here"));
    }
    Ok(bytes)
}

fn int_in<T: TryFrom<i64>>(v: &Value, key: &str, what: &str) -> Result<T, ManifestError> {
    match v {
        Value::Integer(i) => T::try_from(*i)
            .map_err(|_| err(key, Rule::Hid, format!("{i} is out of range for {what}"))),
        other => Err(wrong_type(key.to_string(), "an integer", other)),
    }
}

fn parse_hid(t: &Table) -> Result<Vec<HidEntry>, ManifestError> {
    let Some(items) = opt_array(t, "capabilities", "hid")? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let at = format!("capabilities.hid[{i}]");
        let Value::Table(entry) = item else {
            return Err(wrong_type(at, "a table", item));
        };
        allow_keys(entry, &at, &["vendor", "usage_page", "feature_reports"])?;
        let field = |k: &str| {
            entry
                .get(k)
                .ok_or_else(|| err(path(&at, k), Rule::Missing, "this key is required"))
        };
        let vendor: u16 = int_in(field("vendor")?, &path(&at, "vendor"), "a vendor id")?;
        let usage_page: u16 = int_in(
            field("usage_page")?,
            &path(&at, "usage_page"),
            "a usage page",
        )?;
        let reports_key = path(&at, "feature_reports");
        let Value::Array(raw) = field("feature_reports")? else {
            return Err(wrong_type(
                reports_key,
                "an array",
                field("feature_reports")?,
            ));
        };
        if raw.is_empty() {
            return Err(err(reports_key, Rule::Hid, "needs at least one report id"));
        }
        let mut feature_reports = Vec::with_capacity(raw.len());
        for r in raw {
            let id: u8 = int_in(r, &reports_key, "a report id")?;
            if feature_reports.contains(&id) {
                return Err(err(
                    reports_key,
                    Rule::Hid,
                    format!("report {id} is listed twice"),
                ));
            }
            feature_reports.push(id);
        }
        out.push(HidEntry {
            vendor,
            usage_page,
            feature_reports,
        });
    }
    Ok(out)
}

fn parse_settings(t: Option<&Table>) -> Result<Vec<SettingField>, ManifestError> {
    let Some(t) = t else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(t.len());
    for (key, value) in t {
        let at = path("settings", key);
        let key_ok = key.len() <= MAX_SETTING_KEY_CHARS
            && key.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
            && key
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !key_ok {
            return Err(err(
                at,
                Rule::Settings,
                format!(
                    "a field name is snake_case (a-z, 0-9, '_'; starts with a letter), at most \
                     {MAX_SETTING_KEY_CHARS} characters"
                ),
            ));
        }
        let Value::Table(field) = value else {
            return Err(wrong_type(at, "a table", value));
        };
        out.push(parse_setting(key, &at, field)?);
    }
    Ok(out)
}

fn parse_setting(key: &str, at: &str, f: &Table) -> Result<SettingField, ManifestError> {
    allow_keys(
        f,
        at,
        &["type", "label", "help", "default", "min", "max", "options"],
    )?;
    let ty_text = required_str(f, at, "type")?;
    let ty = SettingType::parse(ty_text).ok_or_else(|| {
        err(
            path(at, "type"),
            Rule::Settings,
            format!("{ty_text:?} is not a field type: bool, int, string, enum or port"),
        )
    })?;
    let label = required_str(f, at, "label")?;
    check_line(label, &path(at, "label"), Rule::Settings, MAX_NAME_CHARS)?;
    let help = opt_str(f, at, "help")?;
    if let Some(help) = help {
        check_line(help, &path(at, "help"), Rule::Settings, 200)?;
    }

    let numeric = matches!(ty, SettingType::Int | SettingType::Port);
    let bound = |k: &str| -> Result<Option<i64>, ManifestError> {
        match f.get(k) {
            None => Ok(None),
            Some(_) if !numeric => Err(err(
                path(at, k),
                Rule::Settings,
                format!("{k} is for int and port fields only"),
            )),
            Some(Value::Integer(i)) => Ok(Some(*i)),
            Some(other) => Err(wrong_type(path(at, k), "an integer", other)),
        }
    };
    let min = bound("min")?;
    let max = bound("max")?;
    if let (Some(lo), Some(hi)) = (min, max)
        && lo > hi
    {
        return Err(err(
            path(at, "min"),
            Rule::Settings,
            format!("min {lo} is above max {hi}"),
        ));
    }
    if ty == SettingType::Port {
        for (k, v) in [("min", min), ("max", max)] {
            if let Some(v) = v
                && !(1..=65535).contains(&v)
            {
                return Err(err(
                    path(at, k),
                    Rule::Settings,
                    format!("{v} is not a port (1 to 65535)"),
                ));
            }
        }
    }

    let options = match f.get("options") {
        None => Vec::new(),
        Some(_) if ty != SettingType::Enum => {
            return Err(err(
                path(at, "options"),
                Rule::Settings,
                "options are for enum fields only",
            ));
        }
        Some(_) => str_list(f, at, "options", Rule::Settings)?
            .unwrap_or_default()
            .into_iter()
            .map(str::to_string)
            .collect(),
    };
    if ty == SettingType::Enum && options.is_empty() {
        return Err(err(
            path(at, "options"),
            Rule::Settings,
            "an enum field needs at least one option",
        ));
    }

    let dkey = path(at, "default");
    let raw = f
        .get("default")
        .ok_or_else(|| err(dkey.clone(), Rule::Missing, "this key is required"))?;
    let default = match (ty, raw) {
        (SettingType::Bool, Value::Boolean(b)) => SettingValue::Bool(*b),
        (SettingType::Int | SettingType::Port, Value::Integer(i)) => {
            let i = *i;
            if ty == SettingType::Port && !(1..=65535).contains(&i) {
                return Err(err(
                    dkey,
                    Rule::Settings,
                    format!("{i} is not a port (1 to 65535)"),
                ));
            }
            if min.is_some_and(|lo| i < lo) || max.is_some_and(|hi| i > hi) {
                return Err(err(
                    dkey,
                    Rule::Settings,
                    format!("{i} is outside min and max"),
                ));
            }
            SettingValue::Int(i)
        }
        (SettingType::String, Value::String(s)) => SettingValue::String(s.clone()),
        (SettingType::Enum, Value::String(s)) => {
            if !options.contains(s) {
                return Err(err(
                    dkey,
                    Rule::Settings,
                    format!("{s:?} is not one of the options"),
                ));
            }
            SettingValue::String(s.clone())
        }
        (_, other) => {
            return Err(err(
                dkey,
                Rule::Settings,
                format!(
                    "a {} field needs a default of that type, not {}",
                    ty.as_str(),
                    type_name(other)
                ),
            ));
        }
    };

    Ok(SettingField {
        key: key.to_string(),
        ty,
        label: label.to_string(),
        help: help.map(str::to_string),
        default,
        min,
        max,
        options,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        for good in ["example.com", "api.example-1.org", "a.b.c.example.net"] {
            assert_eq!(check_host(good), Ok(()), "{good}");
        }
        for bad in [
            "127.0.0.1",
            "::1",
            "[::1]",
            "10.0.0.5",
            "127.1",
            "0x7f.0.0.1",
            "*.example.com",
            "localhost",
            "printer.localhost",
            "example.com:443",
            "https://example.com",
            "example.com/x",
            "Example.com",
            "",
            "-a.example.com",
            "a..example.com",
        ] {
            assert!(check_host(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn sizes() {
        let parse_size = |text| parse_size(text, MAX_STORAGE);
        assert_eq!(parse_size("64KiB"), Ok(65536));
        assert_eq!(parse_size("1MiB"), Ok(1 << 20));
        assert_eq!(parse_size("100B"), Ok(100));
        assert_eq!(parse_size("16MiB"), Ok(MAX_STORAGE));
        // Review finding: a cap above what the host reads let the file grow past reading.
        assert!(parse_size("17MiB").is_err());
        assert!(parse_size("16777217B").is_err());
        for bad in [
            "", "KiB", "64", "64kb", "64 KiB", "064KiB", "0KiB", "-1KiB", "1GiB",
        ] {
            assert!(parse_size(bad).is_err(), "{bad:?}");
        }
    }
}

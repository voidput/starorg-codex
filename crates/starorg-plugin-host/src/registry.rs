//! Registry and dependency graph (spec section 4).
//!
//! [`Registry::register_builtin`] is the only way in during 2.0; it sets the origin itself, so
//! a manifest cannot claim to be built in. [`Registry::seal`] checks the whole set and returns
//! every problem, not the first.

use std::collections::HashMap;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use starorg_plugin_api::{
    Manifest, Party, Plugin, PluginId, Rule, Version, within_private_maximum,
};
use starorg_signals::{Family, Source};

/// Ids starting with this are the compiled-in set (threat model R10).
pub const BUILT_IN_PREFIX: &str = "tools.starorg.";
/// The built-ins' prefix before 2.0.0-alpha's rename (`com.voidput.*`). Still reserved: a
/// plugin that is not built in may not claim it. Ids saved under it (plugin storage files) are
/// moved to [`BUILT_IN_PREFIX`] when a host starts.
pub const LEGACY_BUILT_IN_PREFIX: &str = "com.voidput.";

/// The id of a private slot is this and a number.
pub const PRIVATE_SLOT_PREFIX: &str = "tools.starorg.private";

/// Where a plugin came from. Set by the registry, never by a manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PluginOrigin {
    /// Compiled in and reviewed.
    BuiltIn,
    /// Loaded at run time (P5). No code path creates one in 2.0; the registry tests use it to
    /// hold the built-in-only rules.
    Loaded,
    /// One of the two compiled-in rows for a plugin signed with a key the user added on this PC
    /// (plugin-sandbox spec section 22.15). Its stub is the app's; what runs in it is not.
    PrivateSlot,
}

impl PluginOrigin {
    /// The tier shown next to the name (R12).
    pub const fn tier(self) -> &'static str {
        match self {
            PluginOrigin::BuiltIn => "Built-in",
            PluginOrigin::Loaded => "Loaded",
            PluginOrigin::PrivateSlot => "Private",
        }
    }

    /// Whose plugin it is, as the list groups it: a built-in's manifest says (first party when
    /// it does not); anything loaded is third party whatever its manifest claims, since only a
    /// compiled-in, reviewed plugin can be the app's own.
    pub fn party(self, stated: Option<Party>) -> Party {
        match self {
            PluginOrigin::BuiltIn => stated.unwrap_or(Party::First),
            PluginOrigin::Loaded | PluginOrigin::PrivateSlot => Party::Third,
        }
    }
}

/// One problem `seal()` found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SealError {
    /// Any rule of spec section 2. `id` is the manifest's id, or `#<n>` (registration order)
    /// when the text has none.
    BadManifest {
        id: String,
        why: String,
    },
    DuplicateId(PluginId),
    /// `requires` or `optional` names an id that is not registered.
    UnknownId {
        id: PluginId,
        dep: PluginId,
    },
    /// A cycle over `requires` and `optional` edges together; the first id is repeated last.
    Cycle(Vec<PluginId>),
    /// Two `publish` lists name one family.
    TwoOwners {
        family: Family,
        a: PluginId,
        b: PluginId,
    },
    /// `publish`, `frames` or `trusted` on a plugin that is not built in.
    BuiltInOnly {
        id: PluginId,
        key: &'static str,
    },
    /// A capability a third-party plugin never gets (`screen`, threat model T19), whether it
    /// is loaded or a built-in whose manifest says `party = "third"`.
    NeverThirdParty {
        id: PluginId,
        key: &'static str,
    },
    /// A capability this version grants to no plugin yet (`screen`), asked by a first-party
    /// built-in.
    NotInThisVersion {
        id: PluginId,
        key: &'static str,
    },
    /// A key of a sandboxed plugin (`sign_in`, `secrets`, `log`, `data`,
    /// `values`, `content`, `memory`, or `signal_sources` beyond the game) on a plugin that is not a first-party built-in
    /// (plugin-sandbox spec section 5, rule 1): loaded, or a built-in whose manifest says
    /// `party = "third"`.
    FirstPartyOnly {
        id: PluginId,
        key: &'static str,
    },
    /// A private slot whose stub asks for more than any private plugin may have, or whose id is
    /// no private slot's.
    PrivateSlot {
        id: PluginId,
        why: String,
    },
    /// A `device` kind with `signals`; `holds` without `requires`.
    KindRule {
        id: String,
        why: String,
    },
}

impl fmt::Display for SealError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SealError::BadManifest { id, why } => write!(f, "{id}: bad manifest: {why}"),
            SealError::DuplicateId(id) => write!(f, "{id}: registered twice"),
            SealError::UnknownId { id, dep } => {
                write!(f, "{id}: depends on {dep}, which is not registered")
            }
            SealError::Cycle(path) => {
                let names: Vec<&str> = path.iter().map(PluginId::as_str).collect();
                write!(f, "dependency cycle: {}", names.join(" -> "))
            }
            SealError::TwoOwners { family, a, b } => {
                write!(f, "{}.* is published by both {a} and {b}", family.prefix())
            }
            SealError::BuiltInOnly { id, key } => {
                write!(f, "{id}: capabilities.{key} is for built-in plugins only")
            }
            SealError::NeverThirdParty { id, key } => {
                write!(
                    f,
                    "{id}: capabilities.{key} is never given to a third-party plugin"
                )
            }
            SealError::NotInThisVersion { id, key } => {
                write!(
                    f,
                    "{id}: capabilities.{key} is not available in this version"
                )
            }
            SealError::FirstPartyOnly { id, key } => {
                write!(
                    f,
                    "{id}: capabilities.{key} is for StarOrg's own built-in plugins only"
                )
            }
            SealError::PrivateSlot { id, why } => write!(f, "{id}: {why}"),
            SealError::KindRule { id, why } => write!(f, "{id}: {why}"),
        }
    }
}

/// Every problem of one `seal()`, in a stable order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealErrors(pub Vec<SealError>);

impl fmt::Display for SealErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, e) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{e}")?;
        }
        Ok(())
    }
}

impl std::error::Error for SealErrors {}

struct Pending {
    plugin: Arc<dyn Plugin>,
    origin: PluginOrigin,
    text: Option<&'static str>,
}

/// Plugins before the graph is checked.
pub struct Registry {
    app: Option<Version>,
    pending: Vec<Pending>,
}

impl Default for Registry {
    fn default() -> Self {
        Registry::new()
    }
}

impl Registry {
    pub fn new() -> Registry {
        Registry {
            app: None,
            pending: Vec::new(),
        }
    }

    /// With the app's version, `seal()` also refuses a manifest whose `min_app` is newer.
    pub fn for_app(app: Version) -> Registry {
        Registry {
            app: Some(app),
            pending: Vec::new(),
        }
    }

    /// The ids registered so far, as their manifests give them.
    pub fn ids(&self) -> Vec<PluginId> {
        let manifests = self.pending.iter().filter_map(|p| p.text);
        manifests
            .filter_map(|t| Manifest::parse(t).ok().map(|m| m.id))
            .collect()
    }

    /// The names of the plugins registered so far, as their manifests give them.
    pub fn names(&self) -> Vec<String> {
        let manifests = self.pending.iter().filter_map(|p| p.text);
        manifests
            .filter_map(|t| Manifest::parse(t).ok().map(|m| m.name))
            .collect()
    }

    /// The only way in during 2.0. A plugin that is unavailable is still registered.
    pub fn register_builtin(&mut self, plugin: Arc<dyn Plugin>) {
        self.register(plugin, PluginOrigin::BuiltIn);
    }

    /// A row for a private plugin, with the app's own stub.
    pub fn register_private(&mut self, plugin: Arc<dyn Plugin>) {
        self.register(plugin, PluginOrigin::PrivateSlot);
    }

    pub(crate) fn register(&mut self, plugin: Arc<dyn Plugin>, origin: PluginOrigin) {
        // The one call into plugin code before the host runs; a panic is a bad manifest.
        let text = catch_unwind(AssertUnwindSafe(|| plugin.manifest())).ok();
        self.pending.push(Pending {
            plugin,
            origin,
            text,
        });
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Checks the whole set: every manifest rule, unique ids, known dependencies, no cycle,
    /// one owner per family, built-in-only keys. Returns every problem found.
    pub fn seal(self) -> Result<Sealed, SealErrors> {
        let mut errors = Vec::new();
        let mut nodes: Vec<Node> = Vec::new();
        let mut index: HashMap<PluginId, usize> = HashMap::new();

        for (n, p) in self.pending.into_iter().enumerate() {
            let Some(text) = p.text else {
                errors.push(SealError::BadManifest {
                    id: format!("#{n}"),
                    why: "manifest() panicked".into(),
                });
                continue;
            };
            let manifest = match Manifest::parse(text) {
                Ok(m) => m,
                Err(e) => {
                    let id = Manifest::id_hint(text).unwrap_or_else(|| format!("#{n}"));
                    errors.push(match e.rule {
                        Rule::DeviceSignals | Rule::HoldsWithoutRequires => SealError::KindRule {
                            id,
                            why: e.to_string(),
                        },
                        _ => SealError::BadManifest {
                            id,
                            why: e.to_string(),
                        },
                    });
                    continue;
                }
            };
            let id = manifest.id.clone();
            if let Some(app) = self.app
                && !manifest.fits_app(app)
            {
                errors.push(SealError::BadManifest {
                    id: id.to_string(),
                    why: format!(
                        "needs a newer app: {} or later, this is {app}",
                        manifest.min_app.map(|v| v.to_string()).unwrap_or_default()
                    ),
                });
            }
            if p.origin != PluginOrigin::BuiltIn {
                // The old prefix stays reserved too: nothing loaded may look first-party.
                if p.origin == PluginOrigin::Loaded
                    && let Some(prefix) = [BUILT_IN_PREFIX, LEGACY_BUILT_IN_PREFIX]
                        .into_iter()
                        .find(|p| id.as_str().starts_with(p))
                {
                    errors.push(SealError::BadManifest {
                        id: id.to_string(),
                        why: format!("ids starting with {prefix} are built-in only"),
                    });
                }
                let caps = &manifest.capabilities;
                for (key, used) in [
                    ("publish", !caps.publish.is_empty()),
                    ("frames", !caps.frames.is_empty()),
                    ("trusted", !caps.trusted.is_empty()),
                ] {
                    if used {
                        errors.push(SealError::BuiltInOnly {
                            id: id.clone(),
                            key,
                        });
                    }
                }
            }
            // Screen capture (T19): never for a third party; for nobody yet.
            if manifest.capabilities.screen {
                let key = "screen";
                errors.push(match p.origin.party(manifest.party) {
                    Party::Third => SealError::NeverThirdParty {
                        id: id.clone(),
                        key,
                    },
                    Party::First => SealError::NotInThisVersion {
                        id: id.clone(),
                        key,
                    },
                });
            }
            // The sandbox keys (plugin-sandbox spec section 5, rule 1), after the pattern of
            // `screen`: only a first-party built-in. Anything loaded is third party whatever its
            // manifest says, so a `party` key gives a loaded plugin nothing.
            if p.origin == PluginOrigin::PrivateSlot {
                // Held to the compiled maximum of a private plugin instead. The stub names no
                // host: each one is the package's, and is held to the maximum there.
                let mut refuse = |why: String| {
                    let id = id.clone();
                    errors.push(SealError::PrivateSlot { id, why });
                };
                if !id.as_str().starts_with(PRIVATE_SLOT_PREFIX) {
                    refuse("this is not the id of a private slot".into());
                }
                // Its switches are the app's own ("Sharing"), whose names no package may take.
                let mut stub = manifest.clone();
                stub.settings.clear();
                if let Err(e) = within_private_maximum(&stub, |_| true) {
                    refuse(e.to_string());
                }
            } else if p.origin.party(manifest.party) != Party::First {
                let caps = &manifest.capabilities;
                for (key, used) in [
                    (
                        "signal_sources",
                        caps.signal_sources.has(Source::Replay)
                            || caps.signal_sources.has(Source::Mock),
                    ),
                    ("sign_in", caps.sign_in),
                    ("user_server", caps.user_server),
                    ("secrets", !caps.secrets.is_empty()),
                    ("log", caps.log.is_some()),
                    ("data", caps.data.is_some()),
                    ("values", caps.values.is_some()),
                    ("content", !caps.content.is_empty()),
                    ("memory", caps.memory.is_some()),
                ] {
                    if used {
                        errors.push(SealError::FirstPartyOnly {
                            id: id.clone(),
                            key,
                        });
                    }
                }
            }
            if index.contains_key(&id) {
                errors.push(SealError::DuplicateId(id));
                continue;
            }
            index.insert(id, nodes.len());
            nodes.push(Node {
                plugin: p.plugin,
                origin: p.origin,
                manifest,
            });
        }

        // Unknown dependencies. Edges to them are left out of the graph below.
        for node in &nodes {
            let deps = &node.manifest.depends;
            for dep in deps.requires.iter().chain(&deps.optional) {
                if !index.contains_key(dep) {
                    errors.push(SealError::UnknownId {
                        id: node.manifest.id.clone(),
                        dep: dep.clone(),
                    });
                }
            }
        }

        errors.extend(cycles(&nodes, &index).into_iter().map(SealError::Cycle));

        let mut owners: HashMap<Family, &PluginId> = HashMap::new();
        for node in &nodes {
            for &family in &node.manifest.capabilities.publish {
                match owners.get(&family) {
                    Some(a) => errors.push(SealError::TwoOwners {
                        family,
                        a: (*a).clone(),
                        b: node.manifest.id.clone(),
                    }),
                    None => {
                        owners.insert(family, &node.manifest.id);
                    }
                }
            }
        }

        if !errors.is_empty() {
            return Err(SealErrors(errors));
        }
        let order = start_order(&nodes, &index);
        let mut slots: Vec<Option<Node>> = nodes.into_iter().map(Some).collect();
        let nodes: Vec<Node> = order
            .into_iter()
            .map(|i| slots[i].take().expect("each node once"))
            .collect();
        Ok(Sealed { nodes })
    }
}

/// A registered plugin with its checked manifest.
pub struct Node {
    pub(crate) plugin: Arc<dyn Plugin>,
    pub(crate) origin: PluginOrigin,
    pub(crate) manifest: Manifest,
}

impl Node {
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn origin(&self) -> PluginOrigin {
        self.origin
    }
}

/// A checked set of plugins, in start order.
pub struct Sealed {
    pub(crate) nodes: Vec<Node>,
}

impl Sealed {
    /// Start order: topological over `requires`, registration order among equals. `optional`
    /// edges never order a start. Stop and app exit go in reverse.
    pub fn order(&self) -> Vec<&PluginId> {
        self.nodes.iter().map(|n| &n.manifest.id).collect()
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
}

/// Kahn's algorithm over `requires`, taking the lowest registration index that is ready.
fn start_order(nodes: &[Node], index: &HashMap<PluginId, usize>) -> Vec<usize> {
    let n = nodes.len();
    let mut missing = vec![0usize; n];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, node) in nodes.iter().enumerate() {
        for dep in &node.manifest.depends.requires {
            if let Some(&d) = index.get(dep) {
                missing[i] += 1;
                dependents[d].push(i);
            }
        }
    }
    let mut done = vec![false; n];
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let Some(next) = (0..n).find(|&i| !done[i] && missing[i] == 0) else {
            // A cycle; seal() refuses it before this is called.
            out.extend((0..n).filter(|&i| !done[i]));
            break;
        };
        done[next] = true;
        out.push(next);
        for &d in &dependents[next] {
            missing[d] -= 1;
        }
    }
    out
}

/// Every elementary cycle found by a depth-first walk, each reported once (rotated to start
/// at its lowest registration index).
fn cycles(nodes: &[Node], index: &HashMap<PluginId, usize>) -> Vec<Vec<PluginId>> {
    let edges: Vec<Vec<usize>> = nodes
        .iter()
        .map(|node| {
            let d = &node.manifest.depends;
            d.requires
                .iter()
                .chain(&d.optional)
                .filter_map(|id| index.get(id).copied())
                .collect()
        })
        .collect();
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        OnPath,
        Done,
    }
    fn walk(
        at: usize,
        edges: &[Vec<usize>],
        mark: &mut [Mark],
        path: &mut Vec<usize>,
        found: &mut Vec<Vec<usize>>,
    ) {
        mark[at] = Mark::OnPath;
        path.push(at);
        for &next in &edges[at] {
            match mark[next] {
                Mark::New => walk(next, edges, mark, path, found),
                Mark::OnPath => {
                    let from = path.iter().position(|&p| p == next).unwrap_or(0);
                    let mut cycle: Vec<usize> = path[from..].to_vec();
                    let low = (0..cycle.len()).min_by_key(|&k| cycle[k]).unwrap_or(0);
                    cycle.rotate_left(low);
                    if !found.contains(&cycle) {
                        found.push(cycle);
                    }
                }
                Mark::Done => {}
            }
        }
        path.pop();
        mark[at] = Mark::Done;
    }
    let mut mark = vec![Mark::New; nodes.len()];
    let mut found = Vec::new();
    for start in 0..nodes.len() {
        if mark[start] == Mark::New {
            walk(start, &edges, &mut mark, &mut Vec::new(), &mut found);
        }
    }
    found
        .into_iter()
        .map(|cycle| {
            let mut ids: Vec<PluginId> = cycle
                .iter()
                .map(|&i| nodes[i].manifest.id.clone())
                .collect();
            ids.push(ids[0].clone());
            ids
        })
        .collect()
}

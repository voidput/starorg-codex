//! A plugin's options: its own extra switches under its main switch (v2-plugin-host.md,
//! "Options"). An option is a `bool` field of the manifest's `[settings]` table. The host
//! keeps no state on disk: the app gives it an [`OptionStore`] (`[plugins."<id>"]` in
//! `config.toml`), and a key the store has no value for reads as the manifest's `default`.
//!
//! The Plugins page shows every option as a row; the plugin reads its own through
//! [`starorg_plugin_api::PluginCtx::option`]; the app reads them through
//! [`crate::Host::option`]. Changing one never starts or stops the plugin: the plugin reads
//! the value when it needs it, and the list event tells the app.

use starorg_plugin_api::{SettingField, SettingType, SettingValue};

use crate::host::Shared;

/// Where options are kept. Called from any thread, never under a host lock a plugin takes.
pub trait OptionStore: Send + Sync {
    /// The saved value; `None`: never set (the manifest's default applies).
    fn get(&self, plugin: &str, key: &str) -> Option<bool>;
    /// Saves one value. The text of an error is shown to the user.
    fn set(&self, plugin: &str, key: &str, on: bool) -> Result<(), String>;
}

/// One option as the Plugins page shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionStatus {
    pub key: String,
    pub label: String,
    pub help: Option<String>,
    pub on: bool,
}

/// The `bool` fields of a manifest's `[settings]`, in key order.
pub(crate) fn fields(settings: &[SettingField]) -> impl Iterator<Item = &SettingField> {
    settings.iter().filter(|f| f.ty == SettingType::Bool)
}

fn default_of(f: &SettingField) -> bool {
    matches!(f.default, SettingValue::Bool(true))
}

/// The value of option `key` of plugin `idx`; `None` for a key that is not an option.
pub(crate) fn value(shared: &Shared, idx: usize, key: &str) -> Option<bool> {
    let st = shared.statics.get(idx)?;
    let f = fields(&st.manifest.settings).find(|f| f.key == key)?;
    let saved = shared
        .options
        .as_ref()
        .and_then(|s| s.get(st.manifest.id.as_str(), key));
    Some(saved.unwrap_or_else(|| default_of(f)))
}

/// Every option of plugin `idx`, for its row.
pub(crate) fn statuses(shared: &Shared, idx: usize) -> Vec<OptionStatus> {
    let Some(st) = shared.statics.get(idx) else {
        return Vec::new();
    };
    fields(&st.manifest.settings)
        .map(|f| OptionStatus {
            key: f.key.clone(),
            label: f.label.clone(),
            help: f.help.clone(),
            on: value(shared, idx, &f.key).unwrap_or(false),
        })
        .collect()
}

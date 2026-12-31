//! Text from a pack is plain text: the rule is [`starorg_plugin_host::text`]'s, which a plugin's
//! own text values follow too.

pub use starorg_plugin_host::text::clean;

/// [`clean`], `None` when nothing is left.
pub fn clean_opt(s: Option<&str>, max: usize) -> Option<String> {
    s.map(|s| clean(s, max)).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_left_is_none() {
        assert_eq!(clean_opt(Some(" \u{202D} "), 10), None);
        assert_eq!(clean_opt(Some(" a "), 10).as_deref(), Some("a"));
        assert_eq!(clean_opt(None, 10), None);
    }
}

//! The `starorg-codex://nav/go` link: a spot on a planet or moon, from StarOrg Lab or any other site
//! (docs/user-guide.md#a-place-from-a-website). [`crate::deeplink`] routes it here; the same text can
//! be pasted into the Navigation page.
//!
//! ```text
//! starorg-codex://nav/go?v=1&body=<id>&loc=<x>,<y>,<z>[&n=<name>][&ch=live|ptu][&sel=<Lab id>]
//! ```
//!
//! `loc` is metres in the body's own frame. A link is untrusted: known keys once each, a body of our
//! data, finite numbers inside the zone that turns with it, a name of at most [`MAX_NAME`] visible
//! characters. It only opens the Navigation page on that spot, so it travels on as an
//! [`OpenLink`] and needs no confirm dialog. No Activity line names the place.

use crate::contract::open::{OpenLink, OpenScreen};
use crate::openlink::is_hidden_format;
use starorg_nav::{Vec3, atlas};

/// The host part of the link.
pub const HOST: &str = "nav";
pub const MAX_NAME: usize = 80;
const MAX_SEL: usize = 128;

/// Why a link was refused, for the Activity line and the paste box; none carries a part of the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavRefusal {
    TooLong,
    NotANavLink,
    /// A `v` this app does not know: the link is from a newer site.
    Version,
    /// A key that is unknown, twice there, or has a value of the wrong shape.
    BadValue,
    UnknownBody,
    /// Not on or near the body.
    Outside,
}

impl NavRefusal {
    pub fn reason(self) -> &'static str {
        match self {
            NavRefusal::TooLong => "it is too long",
            NavRefusal::NotANavLink => "it is not a Star Org Codex place link",
            NavRefusal::Version => "it needs a newer version of the app",
            NavRefusal::BadValue => "a part of it is missing or not valid",
            NavRefusal::UnknownBody => "it names a planet or moon the app has no data of",
            NavRefusal::Outside => "its spot is too far from the planet or moon",
        }
    }
}

/// A checked link.
#[derive(Debug, Clone, PartialEq)]
pub struct NavTarget {
    pub body: String,
    pub loc: Vec3,
    /// Empty when the link has none.
    pub name: String,
}

impl NavTarget {
    /// The link again, with what the app uses of it.
    pub fn link(&self) -> String {
        let [x, y, z] = [self.loc.x(), self.loc.y(), self.loc.z()];
        let mut url = tauri::Url::parse(&format!("{}://{HOST}/go", crate::deeplink::SCHEME))
            .expect("a fixed link");
        url.query_pairs_mut()
            .append_pair("v", "1")
            .append_pair("body", &self.body)
            .append_pair("loc", &format!("{x},{y},{z}"));
        if !self.name.is_empty() {
            url.query_pairs_mut().append_pair("n", &self.name);
        }
        url.into()
    }
}

/// Whether `raw` asks for this host. Only routing: [`parse_nav_link`] checks the rest.
pub fn is_nav_link(raw: &str) -> bool {
    crate::openlink::has_host(raw, HOST)
}

pub fn parse_nav_link(raw: &str) -> Result<NavTarget, NavRefusal> {
    if raw.len() > crate::deeplink::MAX_LINK {
        return Err(NavRefusal::TooLong);
    }
    let url = tauri::Url::parse(raw.trim()).map_err(|_| NavRefusal::NotANavLink)?;
    let ours = url.scheme() == crate::deeplink::SCHEME
        && url.host_str().is_some_and(|h| h.eq_ignore_ascii_case(HOST))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.path() == "/go";
    if !ours {
        return Err(NavRefusal::NotANavLink);
    }
    let [mut v, mut body, mut loc, mut name, mut ch, mut sel] = [const { None::<String> }; 6];
    for (key, value) in url.query_pairs() {
        let slot = match &*key {
            "v" => &mut v,
            "body" => &mut body,
            "loc" => &mut loc,
            "n" => &mut name,
            "ch" => &mut ch,
            "sel" => &mut sel,
            _ => return Err(NavRefusal::BadValue),
        };
        if slot.replace(value.into_owned()).is_some() {
            return Err(NavRefusal::BadValue);
        }
    }
    match v.as_deref() {
        Some("1") => {}
        Some(n) if n.parse::<u32>().is_ok_and(|n| n > 1) => return Err(NavRefusal::Version),
        _ => return Err(NavRefusal::BadValue),
    }
    let plain = |s: &str| {
        s.len() <= MAX_SEL
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))
    };
    if ch.is_some_and(|c| c != "live" && c != "ptu") || sel.is_some_and(|s| !plain(&s)) {
        return Err(NavRefusal::BadValue);
    }
    let name = name.unwrap_or_default().trim().to_string();
    if name.chars().count() > MAX_NAME
        || name.chars().any(|c| c.is_control() || is_hidden_format(c))
    {
        return Err(NavRefusal::BadValue);
    }
    let loc = loc.as_deref().and_then(point).ok_or(NavRefusal::BadValue)?;
    let body = body.ok_or(NavRefusal::BadValue)?;
    let known = atlas().body(&body).ok_or(NavRefusal::UnknownBody)?;
    if !(1.0..known.grid).contains(&loc.len()) {
        return Err(NavRefusal::Outside);
    }
    Ok(NavTarget { body, loc, name })
}

/// `x,y,z`: three plain decimal numbers.
fn point(s: &str) -> Option<Vec3> {
    let mut it = s.split(',').map(|n| {
        let plain = !n.is_empty()
            && n.chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '-' | '.'));
        plain.then(|| n.parse::<f64>().ok()).flatten()
    });
    let v = Vec3::new(it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

/// The link as the one the UI takes: the Navigation page, with the link as its text.
pub fn open_link(raw: &str) -> Result<OpenLink, NavRefusal> {
    Ok(OpenLink {
        screen: OpenScreen::Navigation,
        q: parse_nav_link(raw)?.link(),
    })
}

/// The Activity line for a refused link: its length and the reason only.
pub fn refused_line(len: usize, why: NavRefusal) -> String {
    format!(
        "Link: a place link was ignored ({len} characters): {}",
        why.reason()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAB: &str =
        "starorg-codex://nav/go?v=1&body=Nyx1&loc=-861870,164967,488168&n=Western%20Expanse";

    #[test]
    fn a_link_of_the_lab_goes_there_and_back() {
        let t = parse_nav_link(LAB).unwrap();
        assert_eq!(
            (t.body.as_str(), t.name.as_str()),
            ("Nyx1", "Western Expanse")
        );
        assert_eq!(t.loc, Vec3::new(-861870.0, 164967.0, 488168.0));
        assert_eq!(parse_nav_link(&t.link()), Ok(t.clone()));
        assert_eq!(open_link(LAB).unwrap().screen, OpenScreen::Navigation);
        assert!(is_nav_link(LAB) && !crate::openlink::is_open_link(LAB));
        assert!(!is_nav_link("starorg-codex://navigate/go"));
        let more = format!("{LAB}&ch=ptu&sel=s:Nyx1:123");
        assert_eq!(parse_nav_link(&more), Ok(t));
        // Links the Lab's pages made (2026-12-25).
        for (raw, name) in [
            (format!("{LAB}&ch=live"), "Western Expanse"),
            (
                "starorg-codex://nav/go?v=1&body=Nyx1&loc=-693479,-722731,26732&n=Addington's%20Extraction%20Facility&ch=live&sel=s%3ANyx1%3A4147ddf417".into(),
                "Addington's Extraction Facility",
            ),
        ] {
            assert_eq!(parse_nav_link(&raw).unwrap().name, name);
        }
        // Every place of the data makes a link that reads back.
        for p in &atlas().places {
            let t = NavTarget {
                body: atlas().bodies[p.body].id.clone(),
                loc: p.loc,
                name: p.name.clone(),
            };
            assert_eq!(parse_nav_link(&t.link()), Ok(t));
        }
    }

    #[test]
    fn anything_else_is_refused() {
        use NavRefusal::*;
        let base = "starorg-codex://nav/go?v=1&body=Nyx1&loc=";
        let long = format!("{base}1000000,0,0&n={}", "a".repeat(81));
        for (raw, why) in [
            ("starorg-codex://nav/stop?v=1", NotANavLink),
            ("https://nav/go?v=1", NotANavLink),
            ("starorg-codex://a@nav/go?v=1", NotANavLink),
            (&*format!("{LAB}#x"), NotANavLink),
            (&*LAB.replace("v=1", "v=2"), Version),
            (&*LAB.replace("v=1&", ""), BadValue),
            (&*LAB.replace("Nyx1", "Nyx9"), UnknownBody),
            (&*format!("{LAB}&run=1"), BadValue),
            (&*format!("{LAB}&n=again"), BadValue),
            (&*format!("{LAB}&ch=eptu"), BadValue),
            (&*format!("{LAB}&sel=<b>"), BadValue),
            (&*format!("{base}1,2"), BadValue),
            (&*format!("{base}1,2,3,4"), BadValue),
            (&*format!("{base}nan,2,3"), BadValue),
            (&*format!("{base}1e6,2,3"), BadValue),
            (&*format!("{base}0,0,0"), Outside),
            (&*format!("{base}99999999999,0,0"), Outside),
            (&*format!("{base}1000000,0,0&n=a%E2%80%AEb"), BadValue),
            (&*long, BadValue),
            (&*format!("{base}{}", "1".repeat(3000)), TooLong),
        ] {
            assert_eq!(parse_nav_link(raw), Err(why), "{raw}");
        }
    }
}

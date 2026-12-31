//! Pictures of a draft or a design for the assistant (`design_picture`). The app draws them: its
//! own code, sample values, never the screen. Over stdio the app is another process, so the tool
//! writes a request file into the drafts folder, the app's window answers with another, and the
//! tool waits a few seconds. Both files are removed at once; leftovers go with the next request.
//!
//! The request carries the whole document, so the app draws a draft, one of the player's items and
//! a ready-made one the same way: read as an import.

use super::check;
use super::drafts::{Drafts, clean_text, hex16, modified};
use crate::store::{ToolResult, tool_err};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use starorg_core::fsutil;
use std::path::PathBuf;
use std::time::Duration;

pub const REQUEST_FORMAT: &str = "starorg-codex-design-picture-request";
pub const ANSWER_FORMAT: &str = "starorg-codex-design-picture";
pub const VERSION: u32 = 1;
/// The screen shapes a design knows (`SHAPES` in the app's TypeScript).
pub const SHAPES: [&str; 5] = ["strip", "wide", "desk", "tall", "column"];
/// The width and height asked for at most, in pixels, and the least width.
pub const MAX_SIDE: u32 = 1280;
pub const MIN_WIDTH: u32 = 320;
pub const DEFAULT_WIDTH: u32 = 960;
/// Pages a design may have.
pub const MAX_PAGE: u32 = 24;
/// Panels one place may hold (the app's `MAX_TABS`).
pub const MAX_TAB: u32 = 6;
/// How long the tool waits for the app.
pub const WAIT: Duration = Duration::from_secs(12);
/// A request older than this is nobody's any more.
const FRESH: Duration = Duration::from_secs(30);
/// Requests at once.
const MAX_REQUESTS: usize = 4;
const MAX_REQUEST_BYTES: u64 = check::MAX_BYTES as u64 + 4 * 1024;
/// A picture as base64.
pub const MAX_PNG_CHARS: usize = 4 * 1024 * 1024;
const MAX_ANSWER_BYTES: u64 = MAX_PNG_CHARS as u64 + 4 * 1024;

/// A picture the app is asked to draw.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PictureRequest {
    pub format: String,
    pub version: u32,
    pub id: String,
    /// The screen shape; none: the design's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    /// 1 is the first.
    pub page: u32,
    /// The tab open in each place with several panels; none: the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u32>,
    pub width: u32,
    /// The Share file. Untrusted: read it as an import.
    pub document: Value,
}

/// The app's answer: a picture, or why there is none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureAnswer {
    pub format: String,
    pub version: u32,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// A PNG as base64.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub png: Option<String>,
}

impl PictureAnswer {
    pub fn new(id: &str, png: Option<String>, error: Option<String>) -> Self {
        Self {
            format: ANSWER_FORMAT.into(),
            version: VERSION,
            id: id.into(),
            error,
            png,
        }
    }
}

/// `picture-` and 16 lower-case hex digits.
pub fn valid_picture_id(s: &str) -> bool {
    s.strip_prefix("picture-").is_some_and(hex16)
}

/// The id in a request's file name.
pub(super) fn request_name(name: &str) -> Option<String> {
    name.strip_suffix(".request.json")
        .filter(|id| valid_picture_id(id))
        .map(Into::into)
}

/// Whether a file name is a request's or an answer's.
pub(super) fn file_name(name: &str) -> bool {
    name.strip_suffix(".request.json")
        .or_else(|| name.strip_suffix(".answer.json"))
        .is_some_and(valid_picture_id)
}

/// Base64 of something that starts as a PNG does, within the cap.
fn is_png(s: &str) -> bool {
    s.len() <= MAX_PNG_CHARS
        && s.len().is_multiple_of(4)
        && s.starts_with("iVBORw0KGgo")
        && s.trim_end_matches('=')
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

impl Drafts {
    fn picture_file(&self, id: &str, answer: bool) -> ToolResult<PathBuf> {
        if !valid_picture_id(id) {
            return tool_err("that is not a picture id");
        }
        let end = if answer { "answer" } else { "request" };
        Ok(self.dir.join(format!("{id}.{end}.json")))
    }

    /// Asks the app for a picture; gives the id its answer comes under.
    pub fn ask_picture(
        &self,
        document: Value,
        shape: Option<String>,
        page: u32,
        tab: Option<u32>,
        width: u32,
    ) -> ToolResult<String> {
        let _lock = self.locked()?;
        if !self.there()? && std::fs::create_dir_all(&self.dir).is_err() {
            return tool_err("the drafts folder cannot be made");
        }
        self.sweep_pictures()?;
        let (waiting, more) = self.files(request_name)?;
        if more {
            return tool_err(super::drafts::CROWDED);
        }
        if waiting.len() >= MAX_REQUESTS {
            return tool_err("other pictures are being drawn; try again in a moment");
        }
        let id = format!("picture-{}", fsutil::random_id(8));
        let r = PictureRequest {
            format: REQUEST_FORMAT.into(),
            version: VERSION,
            id: id.clone(),
            shape,
            page,
            tab,
            width,
            document,
        };
        self.write(&self.picture_file(&id, false)?, &r, MAX_REQUEST_BYTES)?;
        Ok(id)
    }

    /// The pictures asked for now that have no answer yet. Damaged requests are left out.
    pub fn pictures(&self) -> ToolResult<Vec<PictureRequest>> {
        let (files, _) = self.files(request_name)?;
        Ok(files
            .into_iter()
            .filter(|(_, m)| modified(m).elapsed().is_ok_and(|a| a < FRESH))
            .take(MAX_REQUESTS)
            .filter_map(|(id, _)| self.picture_request(&id).ok().flatten())
            .filter(|r| {
                self.picture_file(&r.id, true)
                    .is_ok_and(|p| std::fs::symlink_metadata(p).is_err())
            })
            .collect())
    }

    fn picture_request(&self, id: &str) -> ToolResult<Option<PictureRequest>> {
        let Some(b) = Self::bytes(&self.picture_file(id, false)?, MAX_REQUEST_BYTES)? else {
            return Ok(None);
        };
        Ok(serde_json::from_slice::<PictureRequest>(&b)
            .ok()
            .filter(|r| {
                r.format == REQUEST_FORMAT
                    && r.version == VERSION
                    && r.id == id
                    && r.shape.as_deref().is_none_or(|s| SHAPES.contains(&s))
                    && (1..=MAX_PAGE).contains(&r.page)
                    && (MIN_WIDTH..=MAX_SIDE).contains(&r.width)
                    && check::document(&r.document).is_ok()
            }))
    }

    /// The app's answer. `false`, and nothing written, when nobody waits for it any more.
    pub fn answer_picture(&self, mut a: PictureAnswer) -> ToolResult<bool> {
        let path = self.picture_file(&a.id, true)?;
        if a.png.as_deref().is_some_and(|p| !is_png(p)) {
            return tool_err("that is not a picture, or it is too large");
        }
        a.error = a.error.map(|e| clean_text(&e, 200));
        let _lock = self.locked()?;
        if !self.there()? || self.picture_request(&a.id)?.is_none() {
            return Ok(false);
        }
        self.write(&path, &a, MAX_ANSWER_BYTES)?;
        Ok(true)
    }

    /// Waits for the app's answer, at most `wait`, then removes the request and the answer.
    /// `None`: no answer came.
    pub fn await_picture(&self, id: &str, wait: Duration) -> ToolResult<Option<PictureAnswer>> {
        let path = self.picture_file(id, true)?;
        let until = std::time::Instant::now() + wait;
        let bytes = loop {
            match Self::bytes(&path, MAX_ANSWER_BYTES) {
                Ok(None) if std::time::Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                r => break r,
            }
        };
        {
            let _lock = self.locked()?;
            self.delete(&self.picture_file(id, false)?)?;
            self.delete(&path)?;
        }
        Ok(bytes?
            .and_then(|b| serde_json::from_slice::<PictureAnswer>(&b).ok())
            .filter(|a| {
                a.format == ANSWER_FORMAT
                    && a.version == VERSION
                    && a.id == id
                    && a.png.as_deref().is_none_or(is_png)
            })
            .map(|mut a| {
                a.error = a.error.map(|e| clean_text(&e, 200));
                a
            }))
    }

    /// Requests and answers nobody waits for any more. The caller holds the lock.
    pub(super) fn sweep_pictures(&self) -> ToolResult<()> {
        let (files, _) = self.files(|n| file_name(n).then(|| n.to_string()))?;
        for (name, m) in files {
            if modified(&m).elapsed().is_ok_and(|a| a > FRESH) {
                self.delete(&self.dir.join(name))?;
            }
        }
        Ok(())
    }
}

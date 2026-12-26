//! Navigation maths (docs/plans/specs/nav-game-overlay.md, step 1).
//!
//! The way from a `/showlocation` line to "turn right 12°, 224 km":
//!
//! 1. [`parse::showlocation`]: x, y, z in metres, in the star system's frame.
//! 2. [`body::Clock::to_local`]: the same point in the body's own frame, which turns with it. A
//!    place on the ground has one fixed point there, so the turn no longer matters after this.
//! 3. [`guide::guide`]: distance along the ground, first bearing, height difference.
//! 4. [`track::Track`]: the point between two fixes, moved on by heading and speed.
//! 5. [`live::Live`]: all of it for one destination, kept up to date from telemetry.
//!
//! [`places`] holds what there is to fly to: the places StarOrg Lab collected on every turning body,
//! with a search and "nearest cave".
//!
//! [`sun`] says whether it is light at a spot and when that changes.
//!
//! The first two steps give the same answers as StarOrg Lab (`src/shared/position`,
//! `src/snares/lib/spin.ts`); `tests/lab.rs` compares them on samples the Lab's code made.
//!
//! This crate reads nothing itself: no clipboard, file, network or game. The caller hands it the
//! text, the bodies (from the game's own data) and the time.

pub mod body;
pub mod guide;
pub mod live;
pub mod parse;
pub mod places;
pub mod sun;
pub mod track;
mod vec3;

pub use body::{Body, Clock, LatLon, lat_lon};
pub use guide::{Guidance, guide, signed};
pub use places::{Atlas, Destination, Found, Place, atlas};
pub use sun::{Daylight, daylight};
pub use track::{Motion, Quality, Track};
pub use vec3::Vec3;

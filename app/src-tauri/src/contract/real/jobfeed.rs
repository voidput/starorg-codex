//! Job progress on its way to the window.
//!
//! Every job step goes through here, so a command without a progress callback of its own
//! ("Read game data") still moves the bar. While a job that reads game data runs, the
//! dataset store reports each dataset it downloads or extracts ([`ReadEvent`]); that becomes
//! the job's `detail` line, so a step that covers many datasets does not sit still.

use crate::contract::types::{JobKind, JobPhase, JobProgress};
use starorg_mcp::store::{ReadEvent, ReadStep};
use std::sync::{Arc, Mutex, PoisonError};

pub type Sink = Arc<dyn Fn(JobProgress) + Send + Sync>;

#[derive(Default)]
struct State {
    sink: Option<Sink>,
    /// The running job that reads game data, as last reported.
    reading: Option<JobProgress>,
    /// Datasets finished since that job's current step began.
    done: u32,
}

#[derive(Default)]
pub struct JobFeed(Mutex<State>);

/// `game-mining-spawns` as shown: `mining-spawns`.
fn short(dataset: &str) -> &str {
    dataset.strip_prefix("game-").unwrap_or(dataset)
}

/// The `detail` line for one dataset event; `done` counts the datasets finished in this step.
pub fn detail(ev: &ReadEvent, done: u32) -> String {
    let name = short(&ev.dataset);
    let what = match ev.step {
        ReadStep::Downloading => format!("{name}: downloading prebuilt data"),
        ReadStep::Extracting => format!("{name}: reading the game files"),
        ReadStep::Done => format!("{name}: done"),
        ReadStep::Failed => format!("{name}: could not be read (see Activity)"),
    };
    match done {
        0 => what,
        n => format!("{what} ({n} read)"),
    }
}

impl JobFeed {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where progress goes (the window's job event). Set once the app exists.
    pub fn set_sink(&self, sink: Sink) {
        self.state().sink = Some(sink);
    }

    /// A job started, moved a step or ended.
    pub fn report(&self, p: &JobProgress) {
        let sink = {
            let mut s = self.state();
            if matches!(p.kind, JobKind::Extract | JobKind::Apply) {
                let same = s.reading.as_ref().is_some_and(|r| r.job == p.job);
                if p.phase == JobPhase::Running {
                    // A second such job does not take over the detail line of the first.
                    if same || s.reading.is_none() {
                        if !s.reading.as_ref().is_some_and(|r| same && r.step == p.step) {
                            s.done = 0;
                        }
                        s.reading = Some(p.clone());
                    }
                } else if same {
                    s.reading = None;
                    s.done = 0;
                }
            }
            s.sink.clone()
        };
        if let Some(sink) = sink {
            sink(p.clone());
        }
    }

    /// The dataset store read, or is reading, one dataset.
    pub fn dataset(&self, ev: &ReadEvent) {
        let out = {
            let mut s = self.state();
            if ev.step == ReadStep::Done {
                s.done += 1;
            }
            let done = s.done;
            let Some(job) = s.reading.as_mut() else {
                return;
            };
            if job
                .channel
                .as_deref()
                .is_some_and(|c| !c.eq_ignore_ascii_case(&ev.channel))
            {
                return;
            }
            job.detail = Some(detail(ev, done));
            s.reading.clone().zip(s.sink.clone())
        };
        if let Some((job, sink)) = out {
            sink(job);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: &str, step: u32, phase: JobPhase) -> JobProgress {
        JobProgress {
            job: id.into(),
            kind: JobKind::Extract,
            channel: Some("LIVE".into()),
            phase,
            step,
            steps: 5,
            label: "Reading mining data".into(),
            cancellable: false,
            detail: None,
        }
    }

    fn ev(dataset: &str, step: ReadStep) -> ReadEvent {
        ReadEvent {
            channel: "LIVE".into(),
            dataset: dataset.into(),
            step,
        }
    }

    #[test]
    fn datasets_become_the_detail_of_the_running_read() {
        let feed = JobFeed::default();
        let seen: Arc<Mutex<Vec<JobProgress>>> = Arc::default();
        let log = seen.clone();
        feed.set_sink(Arc::new(move |p| log.lock().unwrap().push(p)));
        // No job: a dataset read (an MCP client, a screen) shows nothing.
        feed.dataset(&ev("game-ships", ReadStep::Extracting));
        assert!(seen.lock().unwrap().is_empty());

        feed.report(&job("job-1", 4, JobPhase::Running));
        feed.dataset(&ev("game-mining", ReadStep::Downloading));
        feed.dataset(&ev("game-mining", ReadStep::Done));
        feed.dataset(&ev("game-bodies", ReadStep::Extracting));
        // Another channel's dataset is not this job's.
        feed.dataset(&ReadEvent {
            channel: "PTU".into(),
            ..ev("game-ships", ReadStep::Extracting)
        });
        let details: Vec<Option<String>> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|p| p.detail.clone())
            .collect();
        assert_eq!(
            details,
            [
                None,
                Some("mining: downloading prebuilt data".into()),
                Some("mining: done (1 read)".into()),
                Some("bodies: reading the game files (1 read)".into()),
            ]
        );
        // The next step starts its count again; the end clears the job.
        feed.report(&job("job-1", 5, JobPhase::Running));
        feed.dataset(&ev("game-npc-loadouts", ReadStep::Extracting));
        assert_eq!(
            seen.lock().unwrap().last().unwrap().detail.as_deref(),
            Some("npc-loadouts: reading the game files")
        );
        feed.report(&job("job-1", 5, JobPhase::Done));
        let n = seen.lock().unwrap().len();
        feed.dataset(&ev("game-ships", ReadStep::Extracting));
        assert_eq!(seen.lock().unwrap().len(), n);
    }
}

//! The mission run history (step M4). Synthetic lines and rows only: fake mission ids and
//! handles (`TestPilot_*`), TEST-NET addresses.

use super::*;
use crate::gamelog::GameLog;
use crate::gamelog::missions::{SharedMissions, key_of};

const M1: &str = "11111111-aaaa-4bbb-8ccc-000000000001";
const M2: &str = "22222222-aaaa-4bbb-8ccc-000000000002";
/// 2026-01-01T10:00:00Z, Unix ms.
const BASE: i64 = 1_767_261_600_000;

fn ts(sec: i64) -> String {
    let (m, s) = (sec / 60, sec % 60);
    let (h, m) = (m / 60, m % 60);
    format!("<2026-01-01T{:02}:{m:02}:{s:02}.000Z> ", 10 + h)
}

fn at(sec: i64) -> i64 {
    BASE + sec * 1000
}

fn run(key: &str, end: Option<i64>, result: MissionResult) -> MissionRun {
    MissionRun {
        key: key.into(),
        contract: Some("Test_Bounty_Easy".into()),
        title: Some("Test Bounty".into()),
        mission_type: Some("Bounty".into()),
        accepted_ms: end.map(|e| e - 60_000),
        ended_ms: end,
        dur_s: end.map(|_| 60.0),
        result,
        shared: false,
    }
}

/// A synthetic Game.log: a join, then M1 completed and M2 withdrawn then expired.
fn log_lines() -> Vec<String> {
    let accept = |sec: i64, mid: &str| {
        vec![
            format!(
                "{}[Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted:  Test Bounty: \" [3] to queue. New queue size: 1, MissionId: [{mid}], ObjectiveId: [] [Team_X][Missions]",
                ts(sec)
            ),
            format!(
                "{}[Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{mid}], generator name [Test_Generator], contract [Test_Bounty_Easy_0], contractDefinitionId[x], objectiveId [y]",
                ts(sec)
            ),
        ]
    };
    let end = |sec: i64, mid: &str, ct: &str| {
        format!(
            "{}[Notice] <EndMission> Ending mission for player. MissionId[{mid}] Player[TestPilot_1] PlayerId[1] CompletionType[{ct}] Reason[Mission Ended] [Team_X]",
            ts(sec)
        )
    };
    let ended = |sec: i64, mid: &str, st: &str| {
        format!(
            "{}[Notice] <MissionEnded> Received MissionEnded push message for: mission_id {mid} - mission_state MISSION_STATE_{st} [Team_X]",
            ts(sec)
        )
    };
    let mut v = vec![format!(
        "{}[Notice] <Join PU> address[192.0.2.7] port[64000] shard[pub_euw1b_1_010] locationId[-1] [Team_X]",
        ts(0)
    )];
    v.extend(accept(10, M1));
    v.push(end(70, M1, "Complete"));
    v.extend(accept(80, M2));
    v.push(end(140, M2, "Deactivate"));
    v.push(ended(140, M2, "EXPIRED"));
    v
}

/// Read the whole log with a fresh reader (the app starting the reader again), seeding the
/// fold with the store's watermark as the host does, then drain into the store.
fn replay(store: &mut RunStore) -> usize {
    let fold = SharedMissions::default();
    if let Some(c) = store.cleared_ms() {
        fold.set_cleared(c);
    }
    let mut log = GameLog::new(false);
    log.set_hook(Box::new(fold.clone()));
    for l in log_lines() {
        log.fold_line(&l);
    }
    store.add(fold.drain_finished())
}

#[test]
fn reading_the_same_log_again_adds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("missions");
    let mut s = RunStore::new(Some(d.clone()));
    assert!(s.is_empty(), "no file yet");
    assert!(replay(&mut s) >= 2);
    let rev = s.revision;
    let rows = s.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].key, key_of(M2), "newest end first");
    assert_eq!(rows[0].result, MissionResult::Expired);
    assert_eq!(rows[1].result, MissionResult::Complete);
    // The live log read again (the reader restarted), and once more from a fresh store.
    assert_eq!(replay(&mut s), 0);
    assert_eq!(s.revision, rev, "nothing written");
    let mut again = RunStore::new(Some(d.clone()));
    assert_eq!(again.rows(), rows);
    assert_eq!(replay(&mut again), 0);
    assert!(!d.join("runs.json.tmp").exists());
    // No mission id in the file: only its one-way key.
    let text = std::fs::read_to_string(d.join(FILE_NAME)).unwrap();
    assert!(!text.contains(M1) && !text.contains(M2) && !text.contains("TestPilot"));
    assert!(text.contains(&key_of(M1)));
}

#[test]
fn the_later_line_per_key_wins() {
    let mut s = RunStore::new(None);
    assert_eq!(
        s.add(vec![run("k1", Some(at(10)), MissionResult::Withdrawn)]),
        1
    );
    // The second end line refines it at the same time.
    assert_eq!(
        s.add(vec![run("k1", Some(at(10)), MissionResult::Expired)]),
        1
    );
    // Read again from the first end line: expired is never turned back.
    assert_eq!(
        s.add(vec![run("k1", Some(at(10)), MissionResult::Withdrawn)]),
        0
    );
    assert_eq!(s.rows()[0].result, MissionResult::Expired);
    // The same mission ended again later (it came back after a rejoin): the later end wins.
    assert_eq!(
        s.add(vec![run("k1", Some(at(90)), MissionResult::Complete)]),
        1
    );
    // An older end of it (an older log read later) does not.
    assert_eq!(s.add(vec![run("k1", Some(at(20)), MissionResult::Fail)]), 0);
    let rows = s.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].ended_ms, rows[0].result),
        (Some(at(90)), MissionResult::Complete)
    );
    // No end time: never kept.
    assert_eq!(s.add(vec![run("k2", None, MissionResult::Complete)]), 0);
}

#[test]
fn clear_survives_replay_and_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("missions");
    let mut s = RunStore::new(Some(d.clone()));
    replay(&mut s);
    assert_eq!(s.len(), 2);
    // Cleared after the log's runs ended (wall time).
    s.clear(at(3600)).unwrap();
    assert!(s.is_empty());
    assert_eq!(
        replay(&mut s),
        0,
        "the same log read again brings nothing back"
    );
    let mut again = RunStore::new(Some(d.clone()));
    assert_eq!(again.cleared_ms(), Some(at(3600)));
    assert_eq!(replay(&mut again), 0, "nor after a restart");
    assert!(again.rows().is_empty());
    // An earlier Clear never moves the watermark back.
    again.clear(at(10)).unwrap();
    assert_eq!(again.cleared_ms(), Some(at(3600)));
    // A run that ends after the Clear is kept.
    assert_eq!(
        again.add(vec![run("k9", Some(at(3700)), MissionResult::Complete)]),
        1
    );
    assert_eq!(RunStore::new(Some(d)).rows().len(), 1);
}

#[test]
fn the_running_fold_honours_a_clear() {
    let fold = SharedMissions::default();
    let mut log = GameLog::new(false);
    log.set_hook(Box::new(fold.clone()));
    for l in log_lines() {
        log.fold_line(&l);
    }
    assert_eq!(fold.view(at(200)).recent.len(), 2);
    fold.set_cleared(at(3600));
    let v = fold.view(at(3601));
    assert!(v.recent.is_empty() && v.runs_held == 0);
    assert!(fold.drain_finished().is_empty(), "nothing left to write");
    // The log read again through the same fold: the old runs stay out; counters still count.
    log.reset();
    for l in log_lines() {
        log.fold_line(&l);
    }
    let v = fold.view(at(3602));
    assert!(v.recent.is_empty());
    assert_eq!(v.session.counts.complete, 1);
    assert!(fold.drain_finished().is_empty());
}

#[test]
fn capped_by_rows_and_bytes_and_a_bad_file_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("missions");
    let mut s = RunStore::new(Some(d.clone()));
    let many: Vec<MissionRun> = (0..MAX_ROWS as i64 + 10)
        .map(|i| run(&format!("k{i}"), Some(at(i)), MissionResult::Complete))
        .collect();
    s.add(many);
    let rows = s.rows();
    assert_eq!(rows.len(), MAX_ROWS);
    assert_eq!(
        rows.last().unwrap().ended_ms,
        Some(at(10)),
        "the oldest went"
    );
    assert!(std::fs::metadata(d.join(FILE_NAME)).unwrap().len() as usize <= MAX_FILE_BYTES);
    // Long rows: the byte cap cuts the oldest.
    let mut big = RunStore::new(Some(dir.path().join("big")));
    let long = "x".repeat(400);
    big.add(
        (0..MAX_ROWS as i64)
            .map(|i| {
                let mut r = run(&format!("b{i}"), Some(at(i)), MissionResult::Fail);
                r.contract = Some(long.clone());
                r
            })
            .collect(),
    );
    let n = big.len();
    assert!(n < MAX_ROWS && n > 0);
    assert!(
        std::fs::metadata(dir.path().join("big").join(FILE_NAME))
            .unwrap()
            .len() as usize
            <= MAX_FILE_BYTES
    );
    // A broken file reads as empty, says so, and is kept aside before the next write.
    std::fs::write(d.join(FILE_NAME), b"{not json").unwrap();
    let mut broken = RunStore::new(Some(d.clone()));
    assert!(broken.rows().is_empty());
    assert!(broken.error.is_some());
    broken.add(vec![run("k1", Some(at(1)), MissionResult::Complete)]);
    assert_eq!(
        std::fs::read(d.join(BAD_NAME)).unwrap(),
        b"{not json".to_vec()
    );
    assert_eq!(RunStore::new(Some(d.clone())).rows().len(), 1);
    // A newer format is shown, never written.
    std::fs::write(
        d.join(FILE_NAME),
        br#"{"format":99,"runs":[{"key":"k5","ended_ms":1,"result":"complete"}]}"#,
    )
    .unwrap();
    let mut newer = RunStore::new(Some(d.clone()));
    assert_eq!(newer.rows().len(), 1);
    assert!(newer.error.is_some());
    newer.add(vec![run("k6", Some(at(2)), MissionResult::Complete)]);
    assert!(newer.clear(at(5)).is_err(), "Clear says it did not clear");
    assert_eq!(newer.cleared_ms(), None);
    let text = std::fs::read_to_string(d.join(FILE_NAME)).unwrap();
    assert!(text.contains("\"format\":99") && !text.contains("k6"));
}

#[test]
fn memory_only_without_a_folder() {
    let mut s = RunStore::new(None);
    assert_eq!(s.usage(), (0, 0));
    s.add(vec![run("k1", Some(at(1)), MissionResult::Complete)]);
    assert!(s.path().is_none());
    let (bytes, files) = s.usage();
    assert!(bytes > 0 && files == 1);
    assert!(s.error.is_none());
}

#[test]
fn titles_are_never_written_and_old_ones_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("missions");
    let mut s = RunStore::new(Some(d.clone()));
    let mut r = run("k1", Some(at(1)), MissionResult::Complete);
    r.title = Some("Bounty on TestPilot_9".into());
    assert_eq!(s.add(vec![r]), 1);
    assert_eq!(s.rows()[0].title, None);
    let text = std::fs::read_to_string(d.join(FILE_NAME)).unwrap();
    assert!(
        !text.contains("TestPilot") && !text.contains("\"title\":\""),
        "{text}"
    );
    // A file an earlier version wrote with titles: dropped on read, and written again.
    std::fs::write(
        d.join(FILE_NAME),
        br#"{"format":1,"runs":[{"key":"k2","contract":"Test_Bounty_Easy","title":"Bounty on TestPilot_9","ended_ms":1,"result":"complete"}]}"#,
    )
    .unwrap();
    let mut old = RunStore::new(Some(d.clone()));
    let rows = old.rows();
    assert_eq!((rows.len(), rows[0].title.as_deref()), (1, None));
    let text = std::fs::read_to_string(d.join(FILE_NAME)).unwrap();
    assert!(!text.contains("TestPilot") && text.contains("k2"), "{text}");
}

#[test]
fn an_unreadable_file_is_never_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("missions");
    // A directory where the file should be: reading it fails with something else than
    // "not found", as a locked or forbidden file would.
    std::fs::create_dir_all(d.join(FILE_NAME)).unwrap();
    std::fs::write(d.join(FILE_NAME).join("keep"), b"x").unwrap();
    let mut s = RunStore::new(Some(d.clone()));
    assert!(s.rows().is_empty());
    let e = s.error.clone().expect("the read error is shown");
    assert!(e.contains("not changed"), "{e}");
    // New runs stay in memory; nothing is written, renamed or set aside.
    assert_eq!(
        s.add(vec![run("k1", Some(at(1)), MissionResult::Complete)]),
        1
    );
    assert_eq!(s.rows().len(), 1);
    assert!(s.clear(at(5)).is_err(), "Clear says it cannot");
    assert_eq!(s.rows().len(), 1, "memory left as it was");
    assert!(d.join(FILE_NAME).is_dir() && d.join(FILE_NAME).join("keep").exists());
    assert!(!d.join(BAD_NAME).exists());
}

#[test]
fn a_long_file_is_cut_to_the_row_cap_on_read() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("missions");
    std::fs::create_dir_all(&d).unwrap();
    let doc = serde_json::json!({
        "format": 1,
        "runs": (0..MAX_ROWS as i64 + 5)
            .map(|i| serde_json::json!({"key": format!("k{i}"), "ended_ms": at(i), "result": "complete"}))
            .collect::<Vec<_>>(),
    });
    std::fs::write(d.join(FILE_NAME), serde_json::to_vec(&doc).unwrap()).unwrap();
    let mut s = RunStore::new(Some(d));
    let rows = s.rows();
    assert_eq!(rows.len(), MAX_ROWS);
    assert_eq!(rows.last().unwrap().key, "k5", "the oldest went");
}

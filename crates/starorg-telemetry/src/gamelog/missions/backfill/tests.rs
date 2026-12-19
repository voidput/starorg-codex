//! Mission backfill over `logbackups/` (step M8). Synthetic lines only: fake mission ids and
//! handles (`TestPilot_*`), TEST-NET addresses.

use super::*;
use crate::gamelog::GameLog;
use crate::gamelog::missions::{MissionResult, SharedMissions};

const M1: &str = "11111111-aaaa-4bbb-8ccc-000000000001";
const M2: &str = "22222222-aaaa-4bbb-8ccc-000000000002";
const M3: &str = "33333333-aaaa-4bbb-8ccc-000000000003";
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

fn accept(sec: i64, mid: &str, title: &str) -> Vec<String> {
    vec![
        format!(
            "{}[Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted:  {title}: \" [3] to queue. New queue size: 1, MissionId: [{mid}], ObjectiveId: [] [Team_X][Missions]",
            ts(sec)
        ),
        format!(
            "{}[Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{mid}], generator name [Test_Generator], contract [Test_Bounty_Easy_0], contractDefinitionId[x], objectiveId [y]",
            ts(sec)
        ),
    ]
}

fn end(sec: i64, mid: &str, ct: &str) -> String {
    format!(
        "{}[Notice] <EndMission> Ending mission for player. MissionId[{mid}] Player[TestPilot_1] PlayerId[1] CompletionType[{ct}] Reason[Mission Ended] [Team_X]",
        ts(sec)
    )
}

fn join(sec: i64) -> String {
    format!(
        "{}[Notice] <Join PU> address[192.0.2.7] port[64000] shard[pub_euw1b_1_010] locationId[-1] [Team_X]",
        ts(sec)
    )
}

/// A join, M1 completed at 70 s, M2 abandoned at 200 s, M3 still open at the end.
fn lines() -> Vec<String> {
    let mut v = vec![join(0)];
    v.extend(accept(10, M1, "Test Bounty"));
    v.push(end(70, M1, "Complete"));
    v.extend(accept(80, M2, "Test Delivery"));
    v.push(end(200, M2, "Abandon"));
    v.extend(accept(300, M3, "Test Salvage"));
    v
}

fn write(dir: &Path, name: &str, lines: &[String]) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(name), lines.join("\r\n") + "\r\n").unwrap();
}

fn read_all(b: &mut MissionBackfill, store: &mut RunStore) -> usize {
    let mut n = 0;
    while !b.is_done() {
        match b.step() {
            Some(Step::Read(rows, mark)) => n += store.add_read(rows, mark),
            Some(Step::Failed(mark)) => store.failed(mark),
            None => {}
        }
    }
    n
}

#[test]
fn backups_are_read_once_and_give_the_live_readers_runs() {
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("logbackups");
    write(&backups, "Game Build(1) 01 Jan 26.log", &lines());
    std::fs::write(backups.join("notes.txt"), "not a log").unwrap();
    std::fs::create_dir_all(backups.join("sub.log")).unwrap();
    let mut store = RunStore::new(Some(dir.path().join("missions")));
    let mut b = MissionBackfill::plan(Some(&backups), &mut store);
    assert_eq!(b.pending(), 1, "only the .log file");
    assert_eq!(read_all(&mut b, &mut store), 2);
    // The same runs as the live reader's fold over the same lines.
    let live = SharedMissions::default();
    let mut log = GameLog::new(false);
    log.set_hook(Box::new(live.clone()));
    for l in lines() {
        log.fold_line(&l);
    }
    let mut want = live.drain_finished();
    want.reverse();
    // The history keeps no title (it can name a player); everything else is the same.
    for r in &mut want {
        r.title = None;
    }
    assert_eq!(store.rows(), want);
    let results: Vec<MissionResult> = store.rows().iter().map(|r| r.result).collect();
    assert_eq!(
        results,
        vec![MissionResult::Abandon, MissionResult::Complete]
    );
    // Marked read: a later start reads nothing, a new store from the same file neither.
    assert!(MissionBackfill::plan(Some(&backups), &mut store).is_done());
    let mut again = RunStore::new(Some(dir.path().join("missions")));
    assert!(MissionBackfill::plan(Some(&backups), &mut again).is_done());
    assert_eq!(again.len(), 2);
    // No folder: nothing to do.
    assert!(MissionBackfill::plan(None, &mut store).is_done());
}

#[test]
fn a_clear_holds_for_backups_read_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("logbackups");
    write(&backups, "a.log", &lines());
    let mut store = RunStore::new(Some(dir.path().join("missions")));
    // Cleared between the two ends: only the later one comes in.
    store.clear(at(100)).unwrap();
    let mut b = MissionBackfill::plan(Some(&backups), &mut store);
    assert_eq!(read_all(&mut b, &mut store), 1);
    let rows = store.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].ended_ms, Some(at(200)));
    // A Clear while a file is being read: the fold drops the run, and so would the store.
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("logbackups");
    write(&backups, "a.log", &lines());
    let mut store = RunStore::new(None);
    let mut b = MissionBackfill::plan(Some(&backups), &mut store);
    b.file_max = 1 << 20;
    store.clear(at(1000)).unwrap();
    b.set_cleared(at(1000));
    assert_eq!(read_all(&mut b, &mut store), 0);
    assert!(store.is_empty());
}

#[test]
fn a_backup_cut_at_the_size_cap_keeps_only_the_runs_that_ended_before_the_cut() {
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("logbackups");
    let all = lines();
    write(&backups, "big.log", &all);
    // Cut just after M1's end line.
    let upto = all.iter().position(|l| l.contains("Complete")).unwrap();
    let cut: usize = all[..=upto].iter().map(|l| l.len() + 2).sum();
    let mut store = RunStore::new(None);
    let mut b = MissionBackfill::plan(Some(&backups), &mut store);
    b.file_max = cut as u64;
    assert_eq!(read_all(&mut b, &mut store), 1);
    assert_eq!(store.rows()[0].result, MissionResult::Complete);
    assert_eq!(b.files_read, 1);
}

#[test]
fn a_chunk_boundary_inside_a_line_is_fine() {
    let text = lines().join("\n") + "\n";
    let bytes = text.as_bytes();
    for split in [1, 17, bytes.len() / 2, bytes.len() - 3] {
        let mut f = BackupFold::new(None);
        f.bytes(&bytes[..split]);
        f.bytes(&bytes[split..]);
        assert_eq!(f.finish().len(), 2, "split at {split}");
    }
    // A last line without a newline is read at the end.
    let mut f = BackupFold::new(None);
    let mut v = lines();
    v.push(end(400, M3, "Fail"));
    f.bytes(v.join("\n").as_bytes());
    assert_eq!(f.finish().len(), 3);
}

#[test]
fn a_failed_read_marks_nothing_and_is_tried_again_a_few_times() {
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("logbackups");
    write(&backups, "gone.log", &lines());
    let mut store = RunStore::new(None);
    for _ in 0..3 {
        let mut b = MissionBackfill::plan(Some(&backups), &mut store);
        assert_eq!(b.pending(), 1);
        std::fs::rename(backups.join("gone.log"), dir.path().join("away.log")).unwrap();
        assert_eq!(read_all(&mut b, &mut store), 0);
        std::fs::rename(dir.path().join("away.log"), backups.join("gone.log")).unwrap();
    }
    assert!(
        MissionBackfill::plan(Some(&backups), &mut store).is_done(),
        "three failures this run"
    );
    assert!(store.is_empty());
}

#[test]
fn the_history_file_holds_no_mission_id_or_handle() {
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("logbackups");
    write(&backups, "a.log", &lines());
    let d = dir.path().join("missions");
    let mut store = RunStore::new(Some(d.clone()));
    let mut b = MissionBackfill::plan(Some(&backups), &mut store);
    read_all(&mut b, &mut store);
    let text = std::fs::read_to_string(d.join(super::super::store::FILE_NAME)).unwrap();
    for bad in [M1, M2, M3, "TestPilot", "192.0.2.7", "pub_euw1b"] {
        assert!(!text.contains(bad), "{bad} in the file");
    }
    assert!(text.contains("\"scanned\""));
}

#[test]
fn an_over_long_line_inside_one_chunk_is_skipped_like_a_joined_one() {
    let max = crate::gamelog::LINE_MAX;
    let feed = |end_line: &str| {
        let mut f = BackupFold::new(None);
        let mut text = [vec![join(0)], accept(10, M1, "Test Bounty")]
            .concat()
            .join("\n");
        text.push('\n');
        text.push_str(end_line);
        text.push('\n');
        f.bytes(text.as_bytes());
        f.finish()
    };
    assert_eq!(
        feed(&end(70, M1, "Complete")).len(),
        1,
        "a normal end line counts"
    );
    let long = format!("{} {}", end(70, M1, "Complete"), "x".repeat(max));
    assert!(long.len() > max);
    assert!(feed(&long).is_empty(), "past LINE_MAX: not read");
}

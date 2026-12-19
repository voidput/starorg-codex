//! The tracked contract overlay (sc-telemetry `tests/test_missions.py`:
//! `test_tracked_contract_overlay_and_telemetry_addr`, `test_tracked_three_valued`,
//! `test_tracked_by_id_sets_expiry_from_ends_at`). Synthetic ids, titles and handles only.

use super::super::{MissionLimitBasis, MissionsState, MissionsView, key_of};
use super::*;
use serde_json::json;

const M1: &str = "11111111-aaaa-4bbb-8ccc-000000000001";
const M2: &str = "22222222-aaaa-4bbb-8ccc-000000000002";
/// 2026-01-01T10:00:00Z, Unix ms.
const BASE: i64 = 1_767_261_600_000;

fn accept(st: &mut MissionsState, sec: i64, mid: &str, title: &str) {
    let t = Some(BASE + sec * 1000);
    st.line(
        &format!(
            "[Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted:  {title}: \" [3] to queue. New queue size: 1, MissionId: [{mid}], ObjectiveId: [] [Team_X][Missions]"
        ),
        t,
    );
    st.line(
        &format!(
            "[Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{mid}], generator name [Test_Generator], contract [Test_Bounty_Easy_0], contractDefinitionId[x], objectiveId [y]"
        ),
        t,
    );
}

fn view(titles: &[(&str, &str)]) -> MissionsView {
    let mut st = MissionsState::default();
    for (i, (mid, title)) in titles.iter().enumerate() {
        accept(&mut st, 10 + 2 * i as i64, mid, title);
    }
    st.view()
}

fn tracked(details: Option<serde_json::Value>) -> serde_json::Value {
    let mut tc = json!({"revision": 1});
    if let Some(d) = details {
        tc["details"] = d;
    }
    json!({"actor": {"state": {"tracked_contract": tc}}})
}

fn apply(mut v: MissionsView, frame: Option<&serde_json::Value>) -> MissionsView {
    overlay(&mut v, frame.and_then(tracked_of));
    v
}

#[test]
fn the_tracked_row_takes_the_frames_objective() {
    let frame = json!({"actor": {"state": {"uec_balance": "5", "player_name": "TestPilot_1",
        "tracked_contract": {"details": {"title": "Test Bounty",
            "current_objective": {"text": "Kill"}, "objectives_completed": 1,
            "objectives_total": 3}}}}});
    let v = apply(view(&[(M1, "Test Bounty")]), Some(&frame));
    let a = &v.active[0];
    assert_eq!(a.tracked, Some(true));
    assert_eq!(a.objective.as_deref(), Some("Kill"));
    assert_eq!((a.objectives_done, a.objectives_total), (Some(1), Some(3)));
    assert_eq!(
        v.tracked_contract,
        TrackedContract {
            present: true,
            has_details: true,
            title: Some("Test Bounty".into()),
            objective: Some("Kill".into()),
            objectives_completed: Some(1),
            objectives_total: Some(3),
            ends_at_ms: None,
            matched: Some(TrackedMatch::Title),
        }
    );
    // Neither the balance nor the handle of the frame gets into the view.
    let s = serde_json::to_string(&v).unwrap();
    assert!(!s.contains("TestPilot") && !s.contains("uec"), "{s}");
}

#[test]
fn tracked_is_three_valued() {
    let base = view(&[(M1, "Test Bounty")]);
    // Nothing tracked: false, summary absent.
    let v = apply(base.clone(), Some(&json!({"actor": {"state": {}}})));
    assert_eq!(v.active[0].tracked, Some(false));
    assert!(!v.tracked_contract.present);
    // No frame at all: the same.
    let v = apply(base.clone(), None);
    assert_eq!(v.active[0].tracked, Some(false));
    assert!(!v.tracked_contract.has_details);
    // The game tracks something but says nothing more: one open contract is still no match.
    let v = apply(base.clone(), Some(&tracked(None)));
    assert_eq!(v.active[0].tracked, None);
    assert_eq!(v.active.len(), 1);
    assert_eq!(
        v.tracked_contract,
        TrackedContract {
            present: true,
            ..TrackedContract::default()
        }
    );
    // Details naming another contract: this row false, a synthesised tracked row in front.
    let v = apply(
        base.clone(),
        Some(&tracked(Some(
            json!({"contract_id": "", "title": "Other Job",
            "objectives_total": 0, "giver_name": "TestPilot_9"}),
        ))),
    );
    let flags: Vec<_> = v.active.iter().map(|a| a.tracked).collect();
    assert_eq!(flags, [Some(true), Some(false)]);
    assert_eq!(v.active[0].key, SYNTH_KEY);
    assert_eq!(v.active[0].title, "Other Job");
    assert_eq!(
        v.active[0].giver, None,
        "never the frame's giver (it can be a player)"
    );
    assert!(!serde_json::to_string(&v).unwrap().contains("TestPilot"));
    assert_eq!(v.tracked_contract.objectives_total, None);
    assert_eq!(v.tracked_contract.matched, Some(TrackedMatch::Synthesised));
    // Empty details name nothing: null again.
    let v = apply(
        base,
        Some(&tracked(Some(json!({"contract_id": "", "title": ""})))),
    );
    assert_eq!(v.active[0].tracked, None);
    assert!(v.tracked_contract.has_details && v.tracked_contract.matched.is_none());
}

#[test]
fn an_id_match_is_unverified_and_its_end_time_wins() {
    let base = view(&[(M1, "Log Title"), (M2, "Second")]);
    let ends = BASE + 1_800_000;
    let v = apply(
        base.clone(),
        Some(&tracked(Some(json!({"contract_id": M1.to_uppercase(),
            "title": "Game Title", "objectives_completed": 0, "objectives_total": 2,
            "ends_at_unix_ms": ends.to_string()})))),
    );
    assert_eq!(v.active.len(), 2);
    let row = |k: &str| v.active.iter().find(|a| a.key == k).unwrap();
    let (a1, a2) = (row(&key_of(M1)), row(&key_of(M2)));
    assert_eq!((a1.tracked, a2.tracked), (Some(true), Some(false)));
    assert_eq!(a1.expires_ms, Some(ends));
    assert_eq!(a1.expires_basis, MissionLimitBasis::Game);
    assert_eq!(
        (a1.objectives_done, a1.objectives_total),
        (Some(0), Some(2))
    );
    assert_eq!(v.tracked_contract.ends_at_ms, Some(ends));
    assert_eq!(v.tracked_contract.objectives_completed, Some(0));
    assert_eq!(v.tracked_contract.matched, Some(TrackedMatch::IdUnverified));
    // The id itself is never in the view, in any case.
    let s = serde_json::to_string(&v).unwrap().to_lowercase();
    assert!(!s.contains("11111111-aaaa"), "{s}");

    // A junk end time is ignored: the row keeps its own expiry (none here).
    let v = apply(
        base.clone(),
        Some(&tracked(Some(
            json!({"title": "Log Title", "ends_at_unix_ms": "soon"}),
        ))),
    );
    let a1 = v.active.iter().find(|a| a.tracked == Some(true)).unwrap();
    assert_eq!(a1.key, key_of(M1));
    assert_eq!(a1.expires_ms, None);
    assert_eq!(a1.expires_basis, MissionLimitBasis::None);
    assert_eq!(v.tracked_contract.ends_at_ms, None);
    assert_eq!(v.tracked_contract.matched, Some(TrackedMatch::Title));

    // The title wins over an id naming another row; an unknown id with no title shows nothing.
    let v = apply(
        base.clone(),
        Some(&tracked(Some(
            json!({"contract_id": M1, "title": "Second", "ends_at_unix_ms": 5}),
        ))),
    );
    assert_eq!(row_tracked(&v), key_of(M2));
    let v = apply(
        base,
        Some(&tracked(Some(
            json!({"contract_id": "33333333-aaaa-4bbb-8ccc-000000000003"}),
        ))),
    );
    assert!(v.active.iter().all(|a| a.tracked == Some(false)));
    assert_eq!(v.active.len(), 2);
    assert!(v.tracked_contract.matched.is_none());
}

fn row_tracked(v: &MissionsView) -> String {
    v.active
        .iter()
        .find(|a| a.tracked == Some(true))
        .map(|a| a.key.clone())
        .unwrap_or_default()
}

#[test]
fn markup_and_a_blueprint_tag_in_the_frames_title() {
    let v = apply(
        view(&[]),
        Some(&tracked(Some(
            json!({"title": "<EM4>[BP]</EM4> Test Salvage: ",
            "objectives_completed": "1", "objectives_total": "2"}),
        ))),
    );
    let a = &v.active[0];
    assert_eq!(
        (a.key.as_str(), a.title.as_str()),
        (SYNTH_KEY, "Test Salvage")
    );
    assert!(a.blueprint && a.contract.is_none() && a.accepted_ms.is_none());
    assert_eq!((a.objectives_done, a.objectives_total), (Some(1), Some(2)));
}

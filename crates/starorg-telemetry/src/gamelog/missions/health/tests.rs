use super::*;

const NOW: i64 = 1_795_000_000_000;

#[test]
fn nothing_logged_on_a_server_is_ok_and_off_a_server_unknown() {
    let h = Health::default();
    let v = h.view(NOW, true);
    assert_eq!(v.level, HealthLevel::Ok);
    assert_eq!(v.score, 100);
    assert!(v.reasons.is_empty());
    assert_eq!(h.view(NOW, false).level, HealthLevel::Unknown);
}

#[test]
fn inventory_failures_count_only_with_enough_requests_in_the_window() {
    let mut h = Health::default();
    // 7 requests, all failed: too few to judge.
    for i in 0..7 {
        h.inventory(Some(NOW - 1000 * i), false);
    }
    let v = h.view(NOW, true);
    assert_eq!(
        (v.level, v.score, v.inventory_requests),
        (HealthLevel::Ok, 100, 7)
    );
    assert_eq!(v.inventory_fail_pct, 100.0);
    // The 8th: 8 of 8 failed, capped at -60.
    h.inventory(Some(NOW - 100), false);
    let v = h.view(NOW, true);
    assert_eq!((v.level, v.score), (HealthLevel::Bad, 40));
    assert_eq!(v.reasons, vec!["inventory 100% failed (5 min, 8 requests)"]);
    // Six minutes later all of them are out of the window.
    let v = h.view(NOW + 360_000, true);
    assert_eq!(
        (v.level, v.score, v.inventory_requests),
        (HealthLevel::Ok, 100, 0)
    );
}

#[test]
fn a_small_failed_share_is_scored_in_proportion() {
    let mut h = Health::default();
    for i in 0..18 {
        h.inventory(Some(NOW - i * 1000), true);
    }
    h.inventory(Some(NOW - 500), false);
    h.inventory(Some(NOW - 600), false);
    // 2 of 20 = 10% -> -25.
    let v = h.view(NOW, true);
    assert_eq!(v.inventory_fail_pct, 10.0);
    assert_eq!((v.level, v.score), (HealthLevel::Degraded, 75));
    // Under 5%: no change.
    let mut h = Health::default();
    for i in 0..40 {
        h.inventory(Some(NOW - i * 1000), i != 0);
    }
    let v = h.view(NOW, true);
    assert_eq!(v.inventory_fail_pct, 2.5);
    assert_eq!(v.score, 100);
}

#[test]
fn drops_cost_more_when_recent_and_count_off_a_server_too() {
    let mut h = Health::default();
    h.dropped(Some(NOW - 120_000));
    let v = h.view(NOW, false);
    // Recent: -25, one drop: -10.
    assert_eq!(
        (v.level, v.score, v.disconnects_1h),
        (HealthLevel::Degraded, 65, 1)
    );
    assert_eq!(v.reasons, vec!["1 dropped connection in the last hour"]);
    // 20 minutes later: not recent any more.
    let v = h.view(NOW + 1_080_000, true);
    assert_eq!((v.level, v.score), (HealthLevel::Ok, 90));
    // More than an hour: gone, and off a server nothing is judged.
    let v = h.view(NOW + 3_600_000, false);
    assert_eq!((v.level, v.disconnects_1h), (HealthLevel::Unknown, 0));
    // At most three count.
    for i in 0..5 {
        h.dropped(Some(NOW - 1000 * i));
    }
    let v = h.view(NOW, true);
    assert_eq!(v.disconnects_1h, 6);
    assert_eq!(v.score, 45);
    assert_eq!(v.level, HealthLevel::Bad);
}

#[test]
fn the_hub_link_down_costs_twenty_until_it_comes_back_or_the_game_restarts() {
    let mut h = Health::default();
    h.hub(true);
    let v = h.view(NOW, true);
    assert_eq!((v.score, v.hub_down), (80, true));
    assert_eq!(v.reasons, vec!["backend hub link down"]);
    h.hub(false);
    assert_eq!(h.view(NOW, true).score, 100);
    h.hub(true);
    h.new_launch();
    assert!(!h.view(NOW, true).hub_down);
}

#[test]
fn reasons_are_at_most_three_and_hold_no_reason_text_or_code() {
    let mut h = Health::default();
    for i in 0..10 {
        h.inventory(Some(NOW - i * 1000), false);
    }
    h.hub(true);
    h.dropped(Some(NOW - 1000));
    let v = h.view(NOW, true);
    assert_eq!(v.reasons.len(), 3);
    assert_eq!(v.score, 0);
    assert!(v.reasons.iter().all(|r| r.chars().count() <= 60));
    let json = serde_json::to_string(&v).unwrap();
    for k in ["cause", "code", "shard", "last_disconnect"] {
        assert!(!json.contains(k), "{k} in {json}");
    }
}

#[test]
fn results_without_a_log_time_are_not_placed() {
    let mut h = Health::default();
    h.inventory(None, false);
    h.dropped(None);
    assert_eq!(h.last_t(), None);
    let v = h.view(NOW, true);
    assert_eq!((v.inventory_requests, v.disconnects_1h), (0, 0));
}

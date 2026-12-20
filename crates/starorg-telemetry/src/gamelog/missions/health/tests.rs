use super::*;

const NOW: i64 = 1_795_000_000_000;

#[test]
fn nothing_logged_on_a_server_is_ok_and_off_a_server_unknown() {
    let h = Health::default();
    let v = h.view(NOW, true, None);
    assert_eq!(v.level, HealthLevel::Ok);
    assert_eq!(v.score, 100);
    assert!(v.reasons.is_empty());
    assert_eq!(h.view(NOW, false, None).level, HealthLevel::Unknown);
}

#[test]
fn inventory_failures_count_only_with_enough_requests_in_the_window() {
    let mut h = Health::default();
    // 7 requests, all failed: too few to judge.
    for i in 0..7 {
        h.inventory(Some(NOW - 1000 * i), false);
    }
    let v = h.view(NOW, true, None);
    assert_eq!(
        (v.level, v.score, v.inventory_requests),
        (HealthLevel::Ok, 100, 7)
    );
    assert_eq!(v.inventory_fail_pct, 100.0);
    // The 8th: 8 of 8 failed, capped at -60.
    h.inventory(Some(NOW - 100), false);
    let v = h.view(NOW, true, None);
    assert_eq!((v.level, v.score), (HealthLevel::Bad, 40));
    assert_eq!(v.reasons, vec!["inventory 100% failed (5 min, 8 requests)"]);
    // Six minutes later all of them are out of the window.
    let v = h.view(NOW + 360_000, true, None);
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
    let v = h.view(NOW, true, None);
    assert_eq!(v.inventory_fail_pct, 10.0);
    assert_eq!((v.level, v.score), (HealthLevel::Degraded, 75));
    // Under 5%: no change.
    let mut h = Health::default();
    for i in 0..40 {
        h.inventory(Some(NOW - i * 1000), i != 0);
    }
    let v = h.view(NOW, true, None);
    assert_eq!(v.inventory_fail_pct, 2.5);
    assert_eq!(v.score, 100);
}

#[test]
fn drops_cost_more_when_recent_and_count_off_a_server_too() {
    let mut h = Health::default();
    h.dropped(Some(NOW - 120_000));
    let v = h.view(NOW, false, None);
    // Recent: -25, one drop: -10.
    assert_eq!(
        (v.level, v.score, v.disconnects_1h),
        (HealthLevel::Degraded, 65, 1)
    );
    assert_eq!(v.reasons, vec!["1 dropped connection in the last hour"]);
    // 20 minutes later: not recent any more.
    let v = h.view(NOW + 1_080_000, true, None);
    assert_eq!((v.level, v.score), (HealthLevel::Ok, 90));
    // More than an hour: gone, and off a server nothing is judged.
    let v = h.view(NOW + 3_600_000, false, None);
    assert_eq!((v.level, v.disconnects_1h), (HealthLevel::Unknown, 0));
    // At most three count.
    for i in 0..5 {
        h.dropped(Some(NOW - 1000 * i));
    }
    let v = h.view(NOW, true, None);
    assert_eq!(v.disconnects_1h, 6);
    assert_eq!(v.score, 45);
    assert_eq!(v.level, HealthLevel::Bad);
}

#[test]
fn the_hub_link_down_costs_twenty_until_it_comes_back_or_the_game_restarts() {
    let mut h = Health::default();
    h.hub(true);
    let v = h.view(NOW, true, None);
    assert_eq!((v.score, v.hub_down), (80, true));
    assert_eq!(v.reasons, vec!["backend hub link down"]);
    h.hub(false);
    assert_eq!(h.view(NOW, true, None).score, 100);
    h.hub(true);
    h.new_launch();
    assert!(!h.view(NOW, true, None).hub_down);
}

#[test]
fn reasons_are_at_most_three_and_hold_no_reason_text_or_code() {
    let mut h = Health::default();
    for i in 0..10 {
        h.inventory(Some(NOW - i * 1000), false);
    }
    h.hub(true);
    h.dropped(Some(NOW - 1000));
    let v = h.view(NOW, true, None);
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
    let v = h.view(NOW, true, None);
    assert_eq!((v.inventory_requests, v.disconnects_1h), (0, 0));
}

fn net(ping: Option<f64>, loss: Option<f64>, fps: Option<f64>) -> ServerNet {
    ServerNet {
        ping_ms: ping,
        packet_loss_pct: loss,
        server_fps: fps,
    }
}

/// Score and reasons of an empty health on a server with `n`.
fn scored(n: ServerNet) -> (u32, Vec<String>) {
    let v = Health::default().view(NOW, true, Some(&n));
    (v.score, v.reasons)
}

#[test]
fn server_fps_costs_15_under_10_and_30_under_5() {
    assert_eq!(scored(net(None, None, Some(10.0))).0, 100);
    assert_eq!(
        scored(net(None, None, Some(9.9))),
        (85, vec!["server at 10 fps".to_string()])
    );
    assert_eq!(scored(net(None, None, Some(5.0))).0, 85);
    assert_eq!(
        scored(net(None, None, Some(4.9))),
        (70, vec!["server at 5 fps".to_string()])
    );
}

#[test]
fn ping_costs_8_from_200_ms_and_15_from_400_ms() {
    assert_eq!(scored(net(Some(199.9), None, None)).0, 100);
    assert_eq!(
        scored(net(Some(200.0), None, None)),
        (92, vec!["ping 200 ms".to_string()])
    );
    assert_eq!(scored(net(Some(399.9), None, None)).0, 92);
    assert_eq!(scored(net(Some(400.0), None, None)).0, 85);
}

#[test]
fn packet_loss_costs_8_from_2_and_15_from_5_percent() {
    assert_eq!(scored(net(None, Some(1.9), None)).0, 100);
    assert_eq!(
        scored(net(None, Some(2.0), None)),
        (92, vec!["packet loss 2%".to_string()])
    );
    assert_eq!(scored(net(None, Some(4.9), None)).0, 92);
    assert_eq!(
        scored(net(None, Some(5.5), None)),
        (85, vec!["packet loss 5.5%".to_string()])
    );
}

#[test]
fn missing_debug_values_never_lower_the_score() {
    let mut h = Health::default();
    h.hub(true);
    let before = h.view(NOW, true, None);
    assert_eq!(h.view(NOW, true, Some(&ServerNet::default())), before);
    assert_eq!(before.score, 80);
}

#[test]
fn debug_values_come_from_game_debug_with_zero_as_no_value() {
    let f = serde_json::json!({"game": {"debug": {
        "network": {"ping_ms": 48.0, "packet_loss_percent": 0.2},
        "server": {"fps": 28.5}}}});
    assert_eq!(
        ServerNet::of(&f),
        Some(net(Some(48.0), Some(0.2), Some(28.5)))
    );
    let zero = serde_json::json!({"game": {"debug": {
        "network": {"ping_ms": 0.0, "packet_loss_percent": 0.0},
        "server": {"fps": 0.0}}}});
    let z = ServerNet::of(&zero).unwrap();
    assert_eq!(z, net(None, Some(0.0), None));
    // Absurd and missing values are absent; no debug block at all is None.
    let odd = serde_json::json!({"game": {"debug": {"network": {"ping_ms": 1e31}}}});
    assert!(!ServerNet::of(&odd).unwrap().any());
    assert_eq!(ServerNet::of(&serde_json::json!({"game": {}})), None);
    assert_eq!(ServerNet::of(&serde_json::json!({})), None);
}

#[test]
fn the_mock_frame_carries_the_debug_values() {
    let schema = crate::mock::schema();
    let raw = crate::json::to_json(&crate::mock::frame(
        &schema,
        1.0,
        &crate::mock::MockState::default(),
    ));
    let n = ServerNet::of(&raw).expect("game.debug in the mock frame");
    assert_eq!(n, net(Some(48.0), Some(0.2), Some(28.5)));
}

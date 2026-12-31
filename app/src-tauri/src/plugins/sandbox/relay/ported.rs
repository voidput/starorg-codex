//! The app's relay tests and where each is for the sandboxed plugin (docs/plans/specs/
//! plugin-sandbox.md, tasks S18a and S18b): old name, new names, and what else to know.
//!
//! | Old file | Tests | Now |
//! |---|---|---|
//! | `relay/tests.rs` | 68 | 57 run as they are over the slot's host; 11 are in [`RENEWALS`] |
//! | `relay/tests_off.rs` | 7 | run as they are |
//! | `relay/tests/team.rs` | 13 | 12 run as they are; one is in [`TEAM_RENEWAL`] |
//! | `relay/tests_session.rs` | 17 | run as they are (the last one came with the port) |
//! | `relay/tests_rooms.rs` | 12 | run as they are |
//! | `relay/session.rs` | 2 | run as they are |
//! | `contract/tests_relay.rs` | 13 | run as they are |
//! | `plugins/relay/tests.rs` | 19 | [`ROW`] |
//!
//! "As they are": the relay host is the same code in both builds, so the same test, under the
//! same name, runs on the built-in relay's host in one and on the slot's in the other
//! (`relay/in_slot.rs`). What is behind the host there is a stand-in. The path from the host
//! through the plugin to a socket is in `tests.rs`, and with the real package in `real_tests.rs`.
//! The tests below read both tables against the files, so a test that goes is missed.

type Moved = (&'static str, &'static [&'static str], &'static str);

/// `relay/tests.rs`: the app's own renewal of a token, which is the plugin's now.
const RENEWALS: &[Moved] = &[
    (
        "a_renewal_in_flight_never_undoes_a_sign_out",
        &[
            "a_renewed_token_after_a_sign_out_is_dropped",
            "a_renewal_in_flight_at_a_sign_out_counts_for_nothing",
        ],
        "",
    ),
    (
        "needs_sign_in_tries_one_renewal_then_asks",
        &[
            "a_renewal_is_kept_and_lifts_4401",
            "the_app_renews_nothing_and_the_grace_time_ends",
            "renewals",
        ],
        "one try and no more is the plugin's",
    ),
    (
        "the_end_of_the_grace_time_stops_before_a_renewal_runs",
        &["the_app_renews_nothing_and_the_grace_time_ends"],
        "",
    ),
    (
        "a_renewal_that_hangs_never_keeps_the_publisher_past_the_grace_time",
        &[
            "the_app_renews_nothing_and_the_grace_time_ends",
            "a_renewal_in_flight_at_a_sign_out_counts_for_nothing",
        ],
        "a post is on a thread of its own",
    ),
    (
        "a_renewal_leaves_the_signed_out_marks_as_they_are",
        &["a_renewed_token_is_kept_without_a_restart_and_leaves_the_marks"],
        "",
    ),
    (
        "a_renewal_that_outlives_its_publisher_reaches_the_next_one",
        &["a_renewed_token_that_outlives_its_publisher_is_the_next_ones"],
        "",
    ),
    (
        "a_renewal_sends_nothing_once_its_publisher_is_gone",
        &[
            "a_renewal_in_flight_at_a_sign_out_counts_for_nothing",
            "an_idle_plugin_has_nothing_and_does_nothing",
        ],
        "",
    ),
    (
        "a_renewal_failing_after_sign_out_leaves_the_card_signed_out",
        &["a_renewal_in_flight_at_a_sign_out_counts_for_nothing"],
        "",
    ),
    (
        "never_two_renewals_at_once",
        &["floods_are_held"],
        "which renewal and when is the plugin's (its `tests/signin.rs`); the host counts posts",
    ),
    (
        "a_renewal_kept_during_a_reconcile_reaches_the_publisher_it_starts",
        &["a_renewed_token_kept_during_a_reconcile_reaches_what_it_starts"],
        "",
    ),
    (
        "a_sign_in_ask_during_another_renewal_is_renewed_once_that_one_is_done",
        &["renewals"],
        "no renewal of an earlier instance is left to wait for",
    ),
];

/// `plugins/relay/tests.rs`: the built-in plugin's row.
const ROW: &[Moved] = &[
    (
        "the_row_follows_start_and_stop_sharing",
        &["the_rows_line_follows_start_and_stop_sharing"],
        "",
    ),
    (
        "the_plugin_switch_never_starts_sharing_and_off_stops_it",
        &[
            "the_relay_follows_its_slot",
            "the_rows_line_follows_start_and_stop_sharing",
        ],
        "",
    ),
    (
        "a_join_link_turns_the_plugin_on_and_nothing_else",
        &[
            "a_join_link_turns_the_plugin_on_and_nothing_else",
            "a_join_link_names_the_plugin_it_needs",
        ],
        "",
    ),
    (
        "an_unread_keyring_is_never_opened_for_the_row",
        &["an_unread_keyring_is_never_opened_for_the_row"],
        "",
    ),
    (
        "the_host_never_starts_a_share_by_itself",
        &["the_plugin_host_never_starts_a_share"],
        "",
    ),
    (
        "a_switch_left_on_without_anything_behind_it_goes_off",
        &["a_switch_left_on_without_anything_behind_it_goes_off"],
        "",
    ),
    (
        "sharing_left_on_before_the_update_waits_for_the_user",
        &[
            "a_start_settles_the_old_table_and_opens_no_keyring",
            "the_import_takes_settings_and_sign_in_over_and_starts_nothing",
        ],
        "an older switch stays in `[relay]`; `only_consent_three_counts` in the core crate",
    ),
    (
        "a_sign_in_after_a_sign_out_starts_nothing",
        &["the_rows_line_follows_start_and_stop_sharing"],
        "",
    ),
    (
        "a_new_address_stops_sharing_and_gets_nothing_of_the_old_one",
        &["a_new_address_stops_sharing_and_gets_nothing_of_the_old_one"],
        "",
    ),
    (
        "the_row_follows_the_connection_and_every_state_has_a_next_step",
        &["the_rows_line_follows_the_connection"],
        "a sandboxed row runs or not; the state is its line",
    ),
    (
        "a_status_read_at_the_same_moment_does_not_leave_the_row_behind",
        &["a_status_read_at_the_same_moment_does_not_leave_the_line_behind"],
        "",
    ),
    (
        "the_row_the_audit_and_the_diagnostics_name_nobody",
        &["the_row_the_audit_and_the_diagnostics_name_nobody"],
        "",
    ),
    (
        "without_the_relay_the_row_says_so_and_nothing_is_read",
        &["the_store_build_follows_the_constant", "no_plugin_no_relay"],
        "",
    ),
    (
        "the_shipped_row_follows_the_build",
        &["the_store_build_follows_the_constant"],
        "",
    ),
    (
        "at_exit_sharing_stops_once",
        &["at_exit_sharing_stops_once"],
        "",
    ),
    (
        "the_manifest_says_where_it_connects",
        &[
            "slot_table_fits_the_totals",
            "a_stub_asks_for_nothing_its_services_cannot_hold",
        ],
        "",
    ),
    (
        "the_whole_path_against_a_relay_on_this_pc",
        &[
            "a_browser_sign_in",
            "a_sign_in_that_does_not_work_says_so",
            "a_share_goes_through_the_plugin",
            "no_reopen_after_a_final_close",
            "from_the_sign_in_to_stop_sharing",
            "renewals",
            "relay_gone_and_back",
        ],
        "the last three with the real package",
    ),
    (
        "a_sign_in_that_does_not_finish_leaves_the_way_open",
        &[
            "a_cancelled_sign_in_leaves_the_way_open",
            "a_sign_in_that_does_not_work_says_so",
        ],
        "the time limit is `starorg-plugin-net`'s",
    ),
    (
        "seeing_the_team_alone_has_its_own_row",
        &["seeing_the_team_alone_has_its_own_line"],
        "",
    ),
];

/// `relay/tests/team.rs`: the same for Need help while a token is renewed.
const TEAM_RENEWAL: &[Moved] = &[(
    "need_help_asks_for_a_sign_in_only_once_the_renewal_failed",
    &["a_renewal_is_kept_and_lifts_4401"],
    "the connection reads as connecting until the plugin gives up (`link.rs`, `locked`)",
)];

/// Files whose every test runs in this build too, but for [`TEAM_RENEWAL`].
const AS_THEY_ARE: &[(&str, usize)] = &[
    (include_str!("../../../relay/tests_off.rs"), 7),
    (include_str!("../../../relay/tests/team.rs"), 13),
    (include_str!("../../../relay/tests_session.rs"), 17),
    (include_str!("../../../relay/tests_rooms.rs"), 12),
    (include_str!("../../../relay/session.rs"), 2),
    (include_str!("../../../contract/tests_relay.rs"), 13),
];

const HOST: &str = include_str!("../../../relay/tests.rs");
const BUILT_IN: &str = include_str!("../../relay/tests.rs");
const NEW: &[&str] = &[
    include_str!("tests.rs"),
    include_str!("slot_tests.rs"),
    include_str!("row_tests.rs"),
    include_str!("old_tests.rs"),
    include_str!("real_tests.rs"),
    include_str!("../tests.rs"),
    include_str!("../../../relay/in_slot.rs"),
];

/// The tests of a file, and whether each is left out of a `relay-plugin` build.
fn tests_in(text: &str) -> Vec<(&str, bool)> {
    let mut found = Vec::new();
    let mut lines = text.lines().map(str::trim);
    while lines.by_ref().any(|l| l == "#[test]") {
        let mut out = false;
        for l in lines.by_ref() {
            out |= l == r#"#[cfg(not(feature = "relay-plugin"))]"#;
            if let Some(name) = l.strip_prefix("fn ") {
                found.push((name.split('(').next().unwrap(), out));
                break;
            }
        }
    }
    found
}

fn names(table: &[Moved]) -> Vec<&'static str> {
    table.iter().map(|(old, ..)| *old).collect()
}

#[test]
fn every_old_test_has_its_place() {
    let host = tests_in(HOST);
    assert_eq!(host.len(), 68);
    let gone: Vec<&str> = (host.iter().filter(|(_, out)| *out))
        .map(|(n, _)| *n)
        .collect();
    assert_eq!(gone, names(RENEWALS));
    let built_in: Vec<&str> = tests_in(BUILT_IN).into_iter().map(|(n, _)| n).collect();
    assert_eq!(built_in, names(ROW));
    for (file, count) in AS_THEY_ARE {
        let all = tests_in(file);
        assert_eq!(all.len(), *count, "{:?}", all.first());
        assert!(
            (all.iter().filter(|(_, out)| *out)).all(|(n, _)| names(TEAM_RENEWAL).contains(n)),
            "{all:?}"
        );
    }
}

#[test]
fn every_new_name_is_a_test() {
    let new: Vec<&str> = (NEW.iter().flat_map(|f| tests_in(f)))
        .map(|(n, _)| n)
        .collect();
    for (old, now, _) in RENEWALS.iter().chain(TEAM_RENEWAL).chain(ROW) {
        assert!(!now.is_empty(), "{old}");
        for n in *now {
            assert!(new.contains(n), "{old}: {n}");
        }
    }
}

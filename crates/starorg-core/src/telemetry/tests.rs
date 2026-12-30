use super::*;
use crate::build::BuildInfo;

fn channel(dir: &Path, branch: Option<&str>) -> Channel {
    Channel {
        name: dir.file_name().unwrap().to_string_lossy().into_owned(),
        dir: dir.to_path_buf(),
        p4k: dir.join("Data.p4k"),
        build: branch.map(|b| BuildInfo {
            branch: b.into(),
            game_version: GameVersion::from_branch(b),
            change: Some(1),
            version: String::new(),
        }),
        build_error: None,
    }
}

#[test]
fn settings_default_off_and_round_trip() {
    let mut cfg = Config::default();
    assert_eq!(settings(&cfg), Settings::default());
    assert!(!settings(&cfg).enabled && !settings(&cfg).triggers && !settings(&cfg).record);
    assert!(!settings(&cfg).gamelog && !settings(&cfg).people && !settings(&cfg).sessions);
    assert!(!settings(&cfg).missions);
    assert_eq!(settings(&cfg).port, DEFAULT_PORT);

    cfg.extra = toml::from_str("[experimental]\nother = \"kept\"\n").unwrap();
    let s = Settings {
        enabled: true,
        port: 50100,
        triggers: true,
        record: true,
        gamelog: true,
        people: true,
        sessions: true,
        missions: true,
    };
    set_settings(&mut cfg, &s).unwrap();
    let text = toml::to_string(&cfg).unwrap();
    let back: Config = toml::from_str(&text).unwrap();
    assert_eq!(settings(&back), s);
    assert!(text.contains("other = \"kept\""), "{text}");
    assert!(set_settings(&mut cfg, &Settings { port: 80, ..s }).is_err());
    assert!(
        !Settings {
            enabled: false,
            ..s
        }
        .record_active()
    );
    assert!(s.record_active());
    assert!(s.sessions_active());
    assert!(s.missions_active());
    assert!(
        !Settings {
            gamelog: false,
            ..s
        }
        .missions_active(),
        "missions ride on Game.log events"
    );
    // The shard history rides on Game.log events, never on Metrics alone.
    assert!(
        !Settings {
            gamelog: false,
            ..s
        }
        .sessions_active()
    );
}

#[test]
fn the_port_pin_is_stored_only_when_chosen() {
    let mut cfg = Config::default();
    assert_eq!(port_pin(&cfg), None);
    set_settings(&mut cfg, &Settings::default()).unwrap();
    let text = toml::to_string(&cfg).unwrap();
    assert!(!text.contains("telemetry_port_pinned"), "{text}");
    set_port_pin(&mut cfg, Some(43123));
    let back: Config = toml::from_str(&toml::to_string(&cfg).unwrap()).unwrap();
    assert_eq!(port_pin(&back), Some(43123));
    // Saving the switches keeps it (another key of the same table).
    let mut back = back;
    set_settings(&mut back, &Settings::default()).unwrap();
    assert_eq!(port_pin(&back), Some(43123));
    // Dropped: no key left behind.
    set_port_pin(&mut back, None);
    let text = toml::to_string(&back).unwrap();
    assert!(
        !text.contains("telemetry_port_pinned") && !text.contains("telemetry_port_dismissed"),
        "{text}"
    );
    assert_eq!(port_pin(&back), None);
    // A hand-edited half or a bad port is no pin.
    for t in [
        "[experimental]\ntelemetry_port_pinned = true\n",
        "[experimental]\ntelemetry_port_dismissed = 43123\n",
        "[experimental]\ntelemetry_port_pinned = true\ntelemetry_port_dismissed = 80\n",
        "[experimental]\ntelemetry_port_pinned = \"yes\"\ntelemetry_port_dismissed = 43123\n",
    ] {
        let cfg: Config = toml::from_str(t).unwrap();
        assert_eq!(port_pin(&cfg), None, "{t}");
    }
    // Only a port that is not the game's or this app's earlier default is a choice.
    for p in [2942, 2943, 2944, 2945, 50051, 80] {
        assert!(!port_is_choice(p), "{p}");
    }
    assert!(port_is_choice(2950) && port_is_choice(40000));
}

#[test]
fn bad_values_read_as_defaults() {
    let cfg: Config = toml::from_str(
        "[experimental]\ntelemetry = \"yes\"\ntelemetry_port = 80\ntelemetry_triggers = true\n",
    )
    .unwrap();
    let s = settings(&cfg);
    assert!(!s.enabled);
    assert_eq!(s.port, DEFAULT_PORT);
    assert!(
        s.triggers && !s.triggers_active(),
        "triggers need telemetry on"
    );
    let cfg: Config =
        toml::from_str("[experimental]\ntelemetry_gamelog = true\ntelemetry_people = true\n")
            .unwrap();
    let s = settings(&cfg);
    assert!(s.gamelog && s.people);
    assert!(
        !s.gamelog_active() && !s.people_active(),
        "Game.log events need telemetry on"
    );
    let s = Settings { enabled: true, ..s };
    assert!(s.gamelog_active() && s.people_active());
    let s = Settings {
        gamelog: false,
        ..s
    };
    assert!(!s.people_active(), "people need Game.log events on");
    let cfg: Config = toml::from_str("[experimental]\ntelemetry_port = 70000\n").unwrap();
    assert_eq!(settings(&cfg).port, DEFAULT_PORT);
    let cfg: Config = toml::from_str("experimental = 3\n").unwrap();
    assert_eq!(settings(&cfg), Settings::default());
}

#[test]
fn eligible_from_5_0() {
    let d = Path::new("/x/PTU");
    assert_eq!(eligible(&channel(d, Some("sc-alpha-5.0.0"))), Ok(()));
    assert_eq!(eligible(&channel(d, Some("sc-alpha-5.1.2-ptu"))), Ok(()));
    assert_eq!(eligible(&channel(d, Some("sc-alpha-6.0"))), Ok(()));
    let old = eligible(&channel(d, Some("sc-alpha-4.10.0"))).unwrap_err();
    assert_eq!(
        old,
        NotEligible::TooOld {
            version: GameVersion {
                major: 4,
                minor: 10,
                patch: 0
            }
        }
    );
    assert!(old.to_string().contains("4.10.0"), "{old}");
    assert_eq!(
        eligible(&channel(d, Some("sc-main"))),
        Err(NotEligible::UnknownVersion)
    );
    assert_eq!(
        eligible(&channel(d, None)),
        Err(NotEligible::UnknownVersion)
    );
}

#[test]
fn game_exe_is_found_case_insensitively() {
    let t = tempfile::tempdir().unwrap();
    let ch = t.path().join("PTU");
    let c = channel(&ch, Some("sc-alpha-5.0.0"));
    std::fs::create_dir_all(&ch).unwrap();
    assert_eq!(game_exe(&c).unwrap(), None);
    std::fs::create_dir_all(ch.join("bin64")).unwrap();
    std::fs::write(ch.join("bin64/starcitizen.EXE"), b"").unwrap();
    assert_eq!(
        game_exe(&c).unwrap(),
        Some(ch.join("bin64/starcitizen.EXE"))
    );
}

#[test]
fn endpoint_is_loopback() {
    assert_eq!(endpoint(2942).to_string(), "127.0.0.1:2942");
    assert!(endpoint(2942).ip().is_loopback());
    assert_eq!(DEFAULT_PORT, 2942);
}

#[test]
fn env_help_per_os() {
    let w = env_help(HelpOs::Windows, 50123);
    assert!(w.starts_with("Optional."), "{w}");
    assert!(w.contains("setx GRPC_CLIENT_SERVER_ENABLED 1"), "{w}");
    assert!(w.contains("    setx GRPC_CLIENT_SERVER_PORT 50123\n"));
    assert!(w.contains("system tray") && w.contains("Quit"));
    let l = env_help(HelpOs::Linux, 50123);
    assert!(l.starts_with("Optional."), "{l}");
    assert!(l.contains("GRPC_CLIENT_SERVER_ENABLED=1"), "{l}");
    assert!(l.contains("    export GRPC_CLIENT_SERVER_PORT=50123\n"));
    assert!(l.contains("Lutris") && l.contains("%command%"));
    assert!(l.contains("sc-launch.sh") && l.contains("ENVIRONMENT VARIABLES"));
    assert!(
        l.contains("    [Env Var] GRPC_CLIENT_SERVER_PORT=50123\n"),
        "{l}"
    );
    for h in [&w, &l] {
        assert!(h.contains("Never set GRPC_CLIENT_SERVER_EXTERNAL"));
        assert!(h.contains("127.0.0.1:2942") && !h.contains("no password"));
    }
}

fn cfg_text(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn configure_user_cfg_on_triggers_off() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    let before = "r_width = 1\r\ng_language = english\r\n";
    std::fs::write(ch.join("USER.cfg"), before).unwrap();
    let mut s = Settings {
        enabled: true,
        ..Settings::default()
    };

    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &s, false).unwrap();
    assert_eq!(
        c.telemetry,
        LineChange::Adopted {
            outcome: AdoptOutcome::Written
        }
    );
    assert_eq!(
        c.displayinfo,
        LineChange::Adopted {
            outcome: AdoptOutcome::Written
        }
    );
    assert_eq!(
        cfg_text(&ch.join("USER.cfg")),
        format!(
            "{before}{}\r\n{}\r\n",
            TELEMETRY.line, TELEMETRY_DISPLAYINFO.line
        )
    );

    s.triggers = true;
    configure_user_cfg(&dirs, &ch, "i/PTU", &s, false).unwrap();
    let on = cfg_text(&ch.join("USER.cfg"));
    assert!(on.ends_with(&format!(
        "{}\r\n{}\r\n{}\r\n",
        TELEMETRY.line, TELEMETRY_DISPLAYINFO.line, TELEMETRY_TRIGGERS.line
    )));

    s.triggers = false;
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &s, false).unwrap();
    assert_eq!(
        c.triggers,
        LineChange::Released {
            outcome: UndoOutcome::Reverted
        }
    );
    assert!(!cfg_text(&ch.join("USER.cfg")).contains("trigger"));
    // Triggers off keeps the displayinfo line.
    assert!(cfg_text(&ch.join("USER.cfg")).contains(TELEMETRY_DISPLAYINFO.line));
    assert_eq!(
        c.displayinfo,
        LineChange::Adopted {
            outcome: AdoptOutcome::AlreadySet
        }
    );

    s.enabled = false;
    s.triggers = true; // ignored while telemetry is off
    configure_user_cfg(&dirs, &ch, "i/PTU", &s, false).unwrap();
    assert_eq!(cfg_text(&ch.join("USER.cfg")), before);
}

#[test]
fn configure_user_cfg_off_removes_the_file_it_created() {
    // No USER.cfg before: the telemetry line creates it, the triggers line finds it. Off
    // takes both out and leaves no file, not an empty one.
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    let on = Settings {
        enabled: true,
        triggers: true,
        ..Settings::default()
    };
    configure_user_cfg(&dirs, &ch, "i/PTU", &on, false).unwrap();
    assert!(cfg_text(&ch.join("user.cfg")).contains(TELEMETRY_TRIGGERS.line));
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &Settings::default(), false).unwrap();
    for l in [c.telemetry, c.triggers, c.displayinfo] {
        assert_eq!(
            l,
            LineChange::Released {
                outcome: UndoOutcome::Reverted
            }
        );
    }
    assert!(!ch.join("user.cfg").exists());
}

#[test]
fn configure_user_cfg_respects_other_value() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    let before = "server.game.telemetry.enabled = 0 ; mine\n";
    std::fs::write(ch.join("USER.cfg"), before).unwrap();
    let s = Settings {
        enabled: true,
        triggers: true,
        ..Settings::default()
    };
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &s, false).unwrap();
    assert_eq!(
        c.telemetry,
        LineChange::Adopted {
            outcome: AdoptOutcome::NeedsDecision { value: "0".into() }
        }
    );
    // No triggers or displayinfo line without the telemetry line.
    assert_eq!(cfg_text(&ch.join("USER.cfg")), before);
    assert_eq!(
        c.displayinfo,
        LineChange::Released {
            outcome: UndoOutcome::NotOurs
        }
    );

    configure_user_cfg(&dirs, &ch, "i/PTU", &s, true).unwrap();
    assert_eq!(
        cfg_text(&ch.join("USER.cfg")),
        format!(
            "{}\n{}\n{}\n",
            TELEMETRY.line, TELEMETRY_TRIGGERS.line, TELEMETRY_DISPLAYINFO.line
        )
    );
    let off = Settings::default();
    configure_user_cfg(&dirs, &ch, "i/PTU", &off, false).unwrap();
    assert_eq!(cfg_text(&ch.join("USER.cfg")), before, "previous line back");
}

#[cfg(unix)]
#[test]
fn configure_user_cfg_shared_symlink() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let shared = t.path().join("shared");
    std::fs::create_dir_all(&shared).unwrap();
    // No file yet: the first channel creates it through the link.
    for ch in ["PTU", "LIVE"] {
        std::fs::create_dir_all(t.path().join(ch)).unwrap();
        std::os::unix::fs::symlink(shared.join("USER.cfg"), t.path().join(ch).join("user.cfg"))
            .unwrap();
    }
    let on = Settings {
        enabled: true,
        triggers: true,
        ..Settings::default()
    };
    let ptu = t.path().join("PTU");
    let live = t.path().join("LIVE");
    configure_user_cfg(&dirs, &ptu, "i/PTU", &on, false).unwrap();
    let c = configure_user_cfg(&dirs, &live, "i/LIVE", &on, false).unwrap();
    assert_eq!(
        c.telemetry,
        LineChange::Adopted {
            outcome: AdoptOutcome::AlreadySet
        }
    );
    assert!(
        std::fs::symlink_metadata(live.join("user.cfg"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let off = Settings::default();
    let c = configure_user_cfg(&dirs, &ptu, "i/PTU", &off, false).unwrap();
    assert!(matches!(
        c.telemetry,
        LineChange::Released {
            outcome: UndoOutcome::StillUsed { .. }
        }
    ));
    assert!(cfg_text(&shared.join("USER.cfg")).contains(TELEMETRY_TRIGGERS.line));
    configure_user_cfg(&dirs, &live, "i/LIVE", &off, false).unwrap();
    // Created through a link: emptied, not removed (as for the language line).
    assert_eq!(cfg_text(&shared.join("USER.cfg")), "");
    assert!(dirs.cfg_dir().read_dir().unwrap().all(|e| {
        let n = e.unwrap().file_name().to_string_lossy().into_owned();
        !n.ends_with(".json")
    }));
    assert!(
        std::fs::symlink_metadata(live.join("user.cfg"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link stays"
    );
}

#[test]
fn alert_settings_default_off_and_round_trip() {
    let mut cfg = Config::default();
    let a = alert_settings(&cfg);
    assert_eq!(a, AlertSettings::default());
    assert_eq!(a.notifications, Notifications::Off);
    assert!(a.overrides.is_empty());
    assert_eq!(a.sounds, sounds::SoundSettings::default());

    // The telemetry switches and the alert settings share the table without clobbering.
    set_settings(
        &mut cfg,
        &Settings {
            enabled: true,
            ..Settings::default()
        },
    )
    .unwrap();
    let mut a = AlertSettings {
        notifications: Notifications::InAppSound,
        overrides: Default::default(),
        sounds: sounds::SoundSettings::migrated(true),
    };
    a.sounds.volume = 40;
    a.sounds.muted = true;
    a.sounds
        .rules
        .insert("g_load".into(), sounds::SoundChoice::tone("siren"));
    a.sounds
        .events
        .insert("qt_route".into(), sounds::SoundChoice::Speech);
    a.overrides.insert(
        "boost_low".into(),
        RuleOverride {
            enabled: Some(false),
            cooldown_s: Some(30.0),
            ..RuleOverride::default()
        },
    );
    a.overrides.insert(
        "hull_half".into(),
        RuleOverride {
            value: Some(0.4),
            rearm: Some(0.5),
            ..RuleOverride::default()
        },
    );
    a.overrides
        .insert("empty_one".into(), RuleOverride::default());
    set_alert_settings(&mut cfg, &a);
    let text = toml::to_string(&cfg).unwrap();
    let back: Config = toml::from_str(&text).unwrap();
    a.overrides.remove("empty_one");
    assert_eq!(alert_settings(&back), a, "{text}");
    assert!(settings(&back).enabled, "{text}");
    // set_settings keeps the alert keys.
    let mut back = back;
    set_settings(&mut back, &Settings::default()).unwrap();
    assert_eq!(alert_settings(&back), a);
    // No overrides: the table goes.
    a.overrides.clear();
    set_alert_settings(&mut back, &a);
    assert!(!toml::to_string(&back).unwrap().contains("telemetry_alerts"));
}

/// A saved change to `missile_warning` (replaced by the missile stages 2 and 3 in 1.13.0) reads
/// as the same change to both new rules, unless one has its own; saving writes the new ids only.
#[test]
fn a_replaced_rule_id_carries_its_settings_to_the_new_rules() {
    let cfg: Config = toml::from_str(
        "[experimental]\ntelemetry_notifications = \"in_app_sound\"\n\
         [experimental.telemetry_alerts]\nmissile_warning = { enabled = false, cooldown_s = 12 }\n\
         missile_incoming = { cooldown_s = 2 }\n\
         [experimental.telemetry_rule_sounds]\nmissile_warning = \"tone_speech:siren\"\n",
    )
    .unwrap();
    let a = alert_settings(&cfg);
    assert!(!a.overrides.contains_key("missile_warning"));
    assert_eq!(
        a.overrides["missile_locked"],
        RuleOverride {
            enabled: Some(false),
            cooldown_s: Some(12.0),
            ..RuleOverride::default()
        }
    );
    // Its own entry wins.
    assert_eq!(a.overrides["missile_incoming"].cooldown_s, Some(2.0));
    assert_eq!(a.overrides["missile_incoming"].enabled, None);
    let siren = sounds::SoundChoice::ToneSpeech {
        tone: "siren".into(),
    };
    assert!(!a.sounds.rules.contains_key("missile_warning"));
    assert_eq!(a.sounds.rules["missile_locked"], siren);
    assert_eq!(a.sounds.rules["missile_incoming"], siren);
    let mut cfg = cfg;
    set_alert_settings(&mut cfg, &a);
    let text = toml::to_string(&cfg).unwrap();
    assert!(!text.contains("missile_warning"), "{text}");
    assert_eq!(alert_settings(&toml::from_str(&text).unwrap()), a);
}

#[test]
fn bad_alert_values_read_as_defaults() {
    let cfg: Config = toml::from_str(
        "[experimental]\ntelemetry_notifications = \"loud\"\ntelemetry_speech = 1\n\
         [experimental.telemetry_alerts]\n\"Bad-Id\" = { enabled = false }\nboost_low = 3\n\
         hull_half = { cooldown_s = 20, value = \"x\" }\n",
    )
    .unwrap();
    let a = alert_settings(&cfg);
    assert_eq!(a.notifications, Notifications::Off);
    assert_eq!(
        a.sounds,
        sounds::SoundSettings::default(),
        "speech = 1 is not true"
    );
    assert_eq!(a.overrides.len(), 1);
    assert_eq!(
        a.overrides["hull_half"],
        RuleOverride {
            cooldown_s: Some(20.0),
            ..RuleOverride::default()
        }
    );
    assert!(valid_rule_id("g_load") && !valid_rule_id("") && !valid_rule_id("A"));
}

/// Existing users hear what they heard before: "In app + sound" with "Spoken callouts" on
/// plays each rule's tone and its callout, off plays the tone alone, and rules without a tone
/// stay silent. Saving once writes the severity keys and drops the old switch, same result.
#[test]
fn the_old_sound_choice_migrates_to_equivalent_defaults() {
    use sounds::{SoundChoice, SoundPlan};
    for speech in [false, true] {
        let cfg: Config = toml::from_str(&format!(
            "[experimental]\ntelemetry_notifications = \"in_app_sound\"\ntelemetry_speech = {speech}\n"
        ))
        .unwrap();
        let a = alert_settings(&cfg);
        assert_eq!(a.notifications, Notifications::InAppSound);
        // Before: the rule's own tone id, plus its speech text when the switch was on.
        let before = |tone: Option<&str>, callout: Option<&str>| {
            tone.map(|t| SoundPlan {
                tone: Some(t.into()),
                speech: callout.filter(|_| speech).map(str::to_string),
                file: None,
                fallback_tone: t.into(),
                voice: None,
            })
        };
        for (id, sev, tone, callout) in [
            ("hull_half", "warn", Some("warn"), Some("Hull half")),
            (
                "hull_critical",
                "critical",
                Some("critical"),
                Some("Hull critical"),
            ),
            ("qt_arrived", "info", Some("info"), Some("Arrived")),
            ("session_dropped", "warn", Some("warn"), None),
            ("session_join", "info", None, None),
        ] {
            let mut now = a
                .sounds
                .plan_rule(id, sev, tone.is_some(), callout, "toast text");
            // The same tone and words; with speech, the default voice's recorded line says them
            // where it has one (none while the default is this computer's voice).
            let line = now.as_mut().and_then(|p| p.voice.take());
            assert_eq!(now, before(tone, callout), "{id} speech={speech}");
            let has = voice::has_line(voice::DEFAULT_VOICE, id);
            assert_eq!(line.is_some(), speech && callout.is_some() && has, "{id}");
        }
        assert!(a.sounds.events.is_empty(), "Game.log events stay silent");
        // Saved once: the old key goes, the severity keys say the same.
        let mut cfg = cfg;
        set_alert_settings(&mut cfg, &a);
        let text = toml::to_string(&cfg).unwrap();
        assert!(!text.contains("telemetry_speech"), "{text}");
        assert_eq!(text.contains("tone_speech:warn"), speech, "{text}");
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(alert_settings(&back), a);
        if !speech {
            assert!(
                !text.contains("telemetry_sound"),
                "defaults are no keys: {text}"
            );
            assert_eq!(a.sounds.warn, SoundChoice::tone("warn"));
        }
    }
}

/// Root or elevated, the switch never touches `USER.cfg`, even without the CLI's or app's
/// start check.
#[test]
fn configure_user_cfg_refuses_when_elevated() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    std::fs::write(ch.join("USER.cfg"), "r_width = 1\n").unwrap();
    let s = Settings {
        enabled: true,
        ..Settings::default()
    };
    let r = crate::fsutil::as_elevated(|| configure_user_cfg(&dirs, &ch, "i/PTU", &s, false));
    let e = r.unwrap_err().to_string();
    assert!(e.contains(crate::fsutil::ELEVATED_REFUSAL), "{e}");
    assert_eq!(cfg_text(&ch.join("USER.cfg")), "r_width = 1\n");
}

/// Telemetry was switched on before the displayinfo line existed: the next configure adds
/// the third line without a switch off and on, and switching off takes all three out.
#[test]
fn configure_user_cfg_adds_displayinfo_to_existing_lines() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    let before = "r_width = 1\n";
    std::fs::write(ch.join("USER.cfg"), before).unwrap();
    let on = Settings {
        enabled: true,
        triggers: true,
        ..Settings::default()
    };
    // The two older lines, adopted the way an older build did it.
    usercfg::adopt(&dirs, &ch, "i/PTU", &TELEMETRY, false).unwrap();
    usercfg::adopt(&dirs, &ch, "i/PTU", &TELEMETRY_TRIGGERS, false).unwrap();
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &on, false).unwrap();
    for (l, want) in [
        (&c.telemetry, AdoptOutcome::AlreadySet),
        (&c.triggers, AdoptOutcome::AlreadySet),
        (&c.displayinfo, AdoptOutcome::Written),
    ] {
        assert_eq!(*l, LineChange::Adopted { outcome: want });
    }
    assert_eq!(
        cfg_text(&ch.join("USER.cfg")),
        format!(
            "{before}{}\n{}\n{}\n",
            TELEMETRY.line, TELEMETRY_TRIGGERS.line, TELEMETRY_DISPLAYINFO.line
        )
    );
    // Again: nothing more is written.
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &on, false).unwrap();
    assert_eq!(
        c.displayinfo,
        LineChange::Adopted {
            outcome: AdoptOutcome::AlreadySet
        }
    );
    configure_user_cfg(&dirs, &ch, "i/PTU", &Settings::default(), false).unwrap();
    assert_eq!(cfg_text(&ch.join("USER.cfg")), before);
}

/// The user's own `displayinfo = 0` is theirs: never replaced (not even with
/// `replace_other`), reported, and left as it is when switching off.
#[test]
fn configure_user_cfg_keeps_the_users_displayinfo_value() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    let before = "server.game.telemetry.debug.displayinfo = 0\r\n";
    std::fs::write(ch.join("USER.cfg"), before).unwrap();
    let on = Settings {
        enabled: true,
        ..Settings::default()
    };
    for replace in [false, true] {
        let c = configure_user_cfg(&dirs, &ch, "i/PTU", &on, replace).unwrap();
        assert_eq!(
            c.displayinfo,
            LineChange::Adopted {
                outcome: AdoptOutcome::NeedsDecision { value: "0".into() }
            }
        );
    }
    // CRLF kept for the line we add.
    assert_eq!(
        cfg_text(&ch.join("USER.cfg")),
        format!("{before}{}\r\n", TELEMETRY.line)
    );
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &Settings::default(), false).unwrap();
    assert_eq!(
        c.displayinfo,
        LineChange::Released {
            outcome: UndoOutcome::NotOurs
        }
    );
    assert_eq!(cfg_text(&ch.join("USER.cfg")), before);
}

/// A byte order mark before the user's own `displayinfo = 0` on the first line: still their
/// line, never overridden by an appended `= 1`.
#[test]
fn configure_user_cfg_sees_the_users_displayinfo_after_a_bom() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    let before = "\u{feff}server.game.telemetry.debug.displayinfo = 0\r\n";
    std::fs::write(ch.join("USER.cfg"), before).unwrap();
    let on = Settings {
        enabled: true,
        ..Settings::default()
    };
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &on, false).unwrap();
    assert_eq!(
        c.displayinfo,
        LineChange::Adopted {
            outcome: AdoptOutcome::NeedsDecision { value: "0".into() }
        }
    );
    assert_eq!(
        cfg_text(&ch.join("USER.cfg")),
        format!("{before}{}\r\n", TELEMETRY.line)
    );
}

/// A fixed passphrase line in USER.cfg: the reference copy the first write makes keeps every
/// other line but not the passphrase's value, and the copy is all that stays after Off.
#[test]
fn reference_copy_never_keeps_the_passphrase() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    let before = "server.game.telemetry.enabled = 1\r\nServer.Game.Telemetry.Passphrase = synthetic-not-a-secret\r\nr_width = 1\r\n";
    std::fs::write(ch.join("USER.cfg"), before).unwrap();
    let on = Settings {
        enabled: true,
        ..Settings::default()
    };
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &on, false).unwrap();
    assert_eq!(
        c.displayinfo,
        LineChange::Adopted {
            outcome: AdoptOutcome::Written
        }
    );
    configure_user_cfg(&dirs, &ch, "i/PTU", &Settings::default(), false).unwrap();
    // The user's own file is untouched by the copy: their passphrase line stays there.
    assert_eq!(cfg_text(&ch.join("USER.cfg")), before);
    let mut copies = 0;
    for e in std::fs::read_dir(dirs.cfg_dir()).unwrap() {
        let text = cfg_text(&e.unwrap().path());
        assert!(!text.contains("synthetic-not-a-secret"), "{text}");
        copies += 1;
        assert!(
            text.starts_with(
                "server.game.telemetry.enabled = 1\r\n; server.game.telemetry.passphrase line"
            ),
            "{text}"
        );
        assert!(text.ends_with("\r\nr_width = 1\r\n"), "{text}");
    }
    assert_eq!(copies, 1);
}

/// Our displayinfo line edited by the user since: switching off leaves their line, takes the
/// others out.
#[test]
fn configure_user_cfg_leaves_an_edited_displayinfo_line() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    std::fs::write(ch.join("USER.cfg"), "r_width = 1\n").unwrap();
    let on = Settings {
        enabled: true,
        ..Settings::default()
    };
    configure_user_cfg(&dirs, &ch, "i/PTU", &on, false).unwrap();
    let edited = cfg_text(&ch.join("USER.cfg")).replace(
        TELEMETRY_DISPLAYINFO.line,
        "server.game.telemetry.debug.displayinfo = 1 ; mine",
    );
    std::fs::write(ch.join("USER.cfg"), &edited).unwrap();
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &Settings::default(), false).unwrap();
    assert_eq!(
        c.displayinfo,
        LineChange::Released {
            outcome: UndoOutcome::ChangedSince
        }
    );
    assert_eq!(
        cfg_text(&ch.join("USER.cfg")),
        "r_width = 1\nserver.game.telemetry.debug.displayinfo = 1 ; mine\n"
    );
}

/// A `USER.cfg` that cannot be written and already has the telemetry line: the missing displayinfo line
/// is a failure of that line only, never an error of the whole change, and nothing is written.
#[cfg(unix)]
#[test]
fn configure_user_cfg_read_only_file_reports_displayinfo() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(&t.path().join("app"));
    let ch = t.path().join("PTU");
    std::fs::create_dir_all(&ch).unwrap();
    let before = format!("{}\n", TELEMETRY.line);
    let p = ch.join("USER.cfg");
    std::fs::write(&p, &before).unwrap();
    // Read-only file in a read-only folder (the write goes through a temp file beside it).
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o444)).unwrap();
    std::fs::set_permissions(&ch, std::fs::Permissions::from_mode(0o555)).unwrap();
    let on = Settings {
        enabled: true,
        ..Settings::default()
    };
    let c = configure_user_cfg(&dirs, &ch, "i/PTU", &on, false).unwrap();
    assert_eq!(
        c.telemetry,
        LineChange::Adopted {
            outcome: AdoptOutcome::AlreadySet
        }
    );
    assert!(
        matches!(&c.displayinfo, LineChange::Failed { reason } if !reason.is_empty()),
        "{:?}",
        c.displayinfo
    );
    assert_eq!(cfg_text(&p), before);
    std::fs::set_permissions(&ch, std::fs::Permissions::from_mode(0o755)).unwrap();
    // No folder at all: the telemetry line fails as before (an error), never a panic.
    assert!(configure_user_cfg(&dirs, &t.path().join("GONE"), "i/GONE", &on, false).is_err());
}

#[test]
fn passphrase_readings_of_the_profile() {
    let xml = r#"<Attributes Version="2">
 <Attr name="GameTelemetryEnabled" value="1"/>
 <Attr name="GameTelemetryPassphrase" value=" a&amp;b c "/>
</Attributes>"#;
    assert_eq!(passphrase_attr(xml).as_deref(), Some("a&b c"));
    assert_eq!(
        passphrase_attr(r#"<Attr name="GameTelemetryPassphrase" value=""/>"#),
        None
    );
    assert_eq!(
        passphrase_attr(r#"<Attr name="PassTime" value="x"/>"#),
        None
    );
    // Attribute order, single quotes, numeric and named entities.
    assert_eq!(
        passphrase_attr(
            "<Attr value='x&#39;y&#x21;&lt;&gt;&quot;' name='GameTelemetryPassphrase' />"
        )
        .as_deref(),
        Some("x'y!<>\"")
    );
    assert_eq!(
        passphrase_attr("<Attr\n\tname=\"GameTelemetryPassphrase\"\n\tvalue=\"tab sep\"/>")
            .as_deref(),
        Some("tab sep")
    );
    // A broken entity stays as written.
    assert_eq!(
        passphrase_attr(r#"<Attr name="GameTelemetryPassphrase" value="a&b"/>"#).as_deref(),
        Some("a&b")
    );
}

#[test]
fn passphrase_readings_of_user_cfg() {
    let cfg = "r_x = 1\n  Server.Game.Telemetry.Passphrase =  open sesame \n";
    assert_eq!(passphrase_cfg(cfg), ["open sesame"]);
    assert!(passphrase_cfg("server.game.telemetry.passphrase =\n").is_empty());
    assert!(passphrase_cfg("server.game.telemetry.passphrase.x = 1\n").is_empty());
    assert!(passphrase_cfg(";server.game.telemetry.passphrase = 1").is_empty());
    assert!(passphrase_cfg("-- server.game.telemetry.passphrase = 1").is_empty());
    // A UTF-8 BOM on line 1 and CRLF.
    assert_eq!(
        passphrase_cfg("\u{feff}server.game.telemetry.passphrase = bom1\r\nr_x = 1\r\n"),
        ["bom1"]
    );
    // The last line wins (the game runs the file top to bottom).
    assert_eq!(
        passphrase_cfg(
            "server.game.telemetry.passphrase = one\nserver.game.telemetry.passphrase = two\n"
        ),
        ["two"]
    );
    // Quotes and a trailing comment: UNVERIFIED, so every reading, unquoted first.
    assert_eq!(
        passphrase_cfg("server.game.telemetry.passphrase = \"q v\"\n"),
        ["q v", "\"q v\""]
    );
    assert_eq!(
        passphrase_cfg("server.game.telemetry.passphrase = word ; note\n"),
        ["word ; note", "word"]
    );
}

#[test]
fn the_field_of_view_is_a_number_that_can_be_one() {
    let file = |rows: &str| format!("<Attributes Version=\"33\">\n{rows}\n</Attributes>");
    let fov = |rows: &str| fov_attr(&file(rows));
    assert_eq!(
        fov(r#"<Attr name="FOVx" value="1"/><Attr name="FOV" value="54.5364"/>"#),
        Some(54.5364)
    );
    assert_eq!(fov("<Attr value=' 60 ' name='FOV' />"), Some(60.0));
    assert_eq!(fov(r#"<Attr name="FOV" value="20"/>"#), Some(20.0));
    assert_eq!(fov(r#"<Attr name="FOV" value="150"/>"#), Some(150.0));
    for bad in ["wide", "", "0", "19.9", "150.1", "-60", "NaN", "inf", "1e9"] {
        assert_eq!(
            fov(&format!(r#"<Attr name="FOV" value="{bad}"/>"#)),
            None,
            "{bad}"
        );
    }
    assert_eq!(fov(r#"<Attr name="FOV"/>"#), None);
    assert_eq!(fov(""), None);
    // Half written: no end of the element yet.
    assert_eq!(fov_attr(r#"<Attributes><Attr name="FOV" value="5"#), None);
}

/// Only the number leaves the file that also holds the passphrase, and the file stays as it was.
#[test]
fn the_field_of_view_reader_gives_nothing_else() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(field_of_view(tmp.path()), None, "no file");
    // As the game may spell it on a case-sensitive disk.
    let prof = tmp.path().join("USER/Client/0/profiles/default");
    std::fs::create_dir_all(&prof).unwrap();
    let file = prof.join("attributes.xml");
    let secret = r#"<Attr name="GameTelemetryPassphrase" value="77"/>"#;
    std::fs::write(&file, secret).unwrap();
    assert_eq!(field_of_view(tmp.path()), None, "never another setting");
    let text = format!(r#"{secret}<Attr name="FOV" value="83.98"/>"#);
    std::fs::write(&file, &text).unwrap();
    assert_eq!(field_of_view(tmp.path()), Some(83.98));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    std::fs::write(&file, vec![b' '; (1 << 20) + 1]).unwrap();
    assert_eq!(field_of_view(tmp.path()), None, "too large");
}

#[test]
fn passphrase_candidates_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let ch = Channel {
        name: "PTU".into(),
        dir: tmp.path().to_path_buf(),
        p4k: tmp.path().join("Data.p4k"),
        build: None,
        build_error: None,
    };
    assert_eq!(passphrase(&ch), None);
    assert_eq!(passphrase_candidates(tmp.path(), None), PassRead::default());
    std::fs::write(
        tmp.path().join("USER.cfg"),
        "server.game.telemetry.passphrase = fromcfg\n",
    )
    .unwrap();
    assert_eq!(passphrase(&ch).as_deref(), Some("fromcfg"));
    let prof = tmp.path().join("user/client/0/Profiles/default");
    std::fs::create_dir_all(&prof).unwrap();
    std::fs::write(
        prof.join("attributes.xml"),
        r#"<Attr name="GameTelemetryPassphrase" value="fromprofile"/>"#,
    )
    .unwrap();
    // Both, different: USER.cfg first (UNVERIFIED which the game honours), then the profile.
    let r = passphrase_candidates(tmp.path(), None);
    let got: Vec<(PassSource, &str)> = r
        .candidates
        .iter()
        .map(|c| (c.source, c.value.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (PassSource::UserCfg, "fromcfg"),
            (PassSource::Profile, "fromprofile")
        ]
    );
    // The source that worked last goes first.
    let r = passphrase_candidates(tmp.path(), Some(PassSource::Profile));
    assert_eq!(r.candidates[0].source, PassSource::Profile);
    // Never a value in Debug.
    assert!(!format!("{r:?}").contains("fromcfg"));
    // The same value twice is one candidate.
    std::fs::write(
        prof.join("attributes.xml"),
        r#"<Attr name="GameTelemetryPassphrase" value="fromcfg"/>"#,
    )
    .unwrap();
    assert_eq!(passphrase_candidates(tmp.path(), None).candidates.len(), 1);
    // A value that cannot be sent is reported by source, not dropped silently.
    std::fs::write(
        tmp.path().join("USER.cfg"),
        "server.game.telemetry.passphrase = caf\u{e9}\n",
    )
    .unwrap();
    let r = passphrase_candidates(tmp.path(), None);
    assert_eq!(
        r.unusable,
        [(PassSource::UserCfg, PassProblem::NotPrintableAscii)]
    );
    assert_eq!(r.candidates.len(), 1);
    assert_eq!(r.candidates[0].source, PassSource::Profile);
}

#[test]
fn passphrase_checks() {
    assert_eq!(check_passphrase("  ok pass  "), Ok("ok pass"));
    assert_eq!(check_passphrase("   "), Err(PassProblem::Empty));
    assert_eq!(
        check_passphrase("caf\u{e9}"),
        Err(PassProblem::NotPrintableAscii)
    );
    assert_eq!(
        check_passphrase("a\tb"),
        Err(PassProblem::NotPrintableAscii)
    );
    assert_eq!(
        check_passphrase(&"x".repeat(PASSPHRASE_MAX)).map(str::len),
        Ok(PASSPHRASE_MAX)
    );
    assert_eq!(
        check_passphrase(&"x".repeat(PASSPHRASE_MAX + 1)),
        Err(PassProblem::TooLong)
    );
}

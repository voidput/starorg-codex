use super::*;

#[derive(Default)]
struct Fake {
    log: Mutex<Vec<String>>,
    back: Mutex<Option<Back>>,
}

impl Grab for Fake {
    fn route(&self) -> Route {
        Route::Direct
    }
    fn start(&self, keys: Keys, back: Back) {
        let keys: Vec<_> = keys
            .iter()
            .map(|(_, k)| k.as_ref().map_or("-".into(), Combo::text))
            .collect();
        lock(&self.log).push(keys.join(" "));
        back.live(Live {
            state: State::On,
            ..Default::default()
        });
        *lock(&self.back) = Some(back);
    }
    fn stop(&self) {
        lock(&self.log).push("stop".into());
    }
}

fn host() -> (Host, Arc<Fake>, Arc<Mutex<Vec<Action>>>) {
    let (h, f, ran) = (Host::default(), Arc::new(Fake::default()), Arc::default());
    let to: Arc<Mutex<Vec<Action>>> = Arc::clone(&ran);
    h.attach(
        Some(f.clone()),
        Hooks {
            act: Box::new(move |a| lock(&to).push(a)),
            changed: Box::new(|| {}),
            refused: Box::new(|| {}),
        },
    );
    (h, f, ran)
}

fn prefs(enabled: bool, keys: &[(&str, &str)]) -> HotkeyPrefs {
    HotkeyPrefs {
        enabled,
        keys: keys
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
    }
}

#[test]
fn off_holds_nothing_and_a_change_lets_go_first() {
    let (h, f, _) = host();
    h.apply(&prefs(false, &[]));
    assert_eq!(h.live().state, State::Off);
    h.apply(&prefs(true, &[]));
    assert_eq!(h.live().state, State::On);
    h.apply(&prefs(
        true,
        &[
            ("overlay-build", ""),
            ("overlay-toggle", "junk"),
            ("overlay-editor", "F13"),
        ],
    ));
    h.apply(&prefs(false, &[]));
    assert_eq!(h.live().state, State::Off);
    assert_eq!(
        *lock(&f.log),
        [
            "stop",
            "stop",
            "Ctrl+Alt+O Ctrl+Alt+B Ctrl+Alt+E",
            "stop",
            "Ctrl+Alt+O - F13",
            "stop"
        ]
    );
}

#[test]
fn a_held_key_runs_once_and_an_old_start_no_more() {
    let (h, f, ran) = host();
    h.apply(&prefs(true, &[]));
    let back = lock(&f.back).clone().unwrap();
    let (a, t) = (Action::OverlayToggle, Instant::now());
    let at = |ms| t + Duration::from_millis(ms);
    back.key_at(a, true, at(0));
    back.key_at(a, true, at(500));
    back.key_at(a, true, at(1000));
    assert_eq!(lock(&ran).len(), 1, "repeats of a held key");
    back.key_at(Action::OverlayEditor, true, at(1000));
    assert_eq!(lock(&ran).len(), 2, "another key");
    back.key_at(a, false, at(1100));
    back.key_at(a, true, at(1200));
    assert_eq!(lock(&ran).len(), 3, "pressed again");
    // Its release was lost.
    back.key_at(a, true, at(5000));
    assert_eq!(lock(&ran).len(), 4);
    h.apply(&prefs(false, &[]));
    back.key_at(a, false, at(6000));
    back.key_at(a, true, at(6100));
    back.live(Live::failed("late"));
    assert_eq!((lock(&ran).len(), h.live().state), (4, State::Off));
}

#[test]
fn ids_and_default_keys_are_sound() {
    for a in Action::ALL {
        assert_eq!(serde_json::json!(a), a.id());
        assert_eq!(Action::from_id(a.id()), Some(a));
        assert_eq!(
            Combo::parse(a.default_key()).unwrap().text(),
            a.default_key()
        );
    }
    // A key never presses anything in the game: no action's code reaches a press.
    for src in [include_str!("mod.rs"), include_str!("direct.rs")] {
        assert!(!src.contains("press("), "no press from a hotkey");
    }
}

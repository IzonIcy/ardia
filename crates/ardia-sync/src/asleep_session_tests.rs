use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ardia_state::actions::{Action, ProfilePatch};
use ardia_state::model::TabPin;
use ardia_state::persistence::session::{LoadOptions, SESSION};
use ardia_state::{BrowserState, DataDir, TabId, WindowId};
use parking_lot::Mutex;
use serde_json::Value;

use super::adapters::pinned::open_tabs::closed_open_tabs;
use super::join_claims_tests::{open_in, pin_as, profile};
use super::rebase_tests::relaunch;
use super::tests::{Mac, mac, open_win, pstr, tmp};

const READ: &str = "https://open.example/read";
const NAVIGATED: &str = "https://open.example/navigated";
const LETTERS: &str = "AB";

fn keyed(s: &BrowserState, key: &TabId) -> Vec<Arc<ardia_state::tabs::Tab>> {
    s.tabs
        .values()
        .filter(|t| t.pin_key() == key.as_str())
        .cloned()
        .collect()
}

fn launch(m: &mut Mac, private: bool) {
    let dir = tmp();
    let saved = m.store.snapshot().session_json();
    std::fs::write(dir.path().join(SESSION), saved).unwrap();
    let options = LoadOptions {
        private_window_only: private,
        ..LoadOptions::default()
    };
    let now = ardia_state::store::now_ms();
    let (state, _, _) = ardia_state::store::load_state(&DataDir::new(dir.path()), options, now);
    relaunch(m, state, &format!("launch{now}"));
    m.cycles(1);
}

fn set_pin(m: &Mac, tab: TabId, pin: TabPin) {
    let pin = Some(pin);
    m.store.dispatch(Action::SetPin { tab, pin }).unwrap();
}

struct Pair {
    here: Mac,
    there: Mac,
    windows: Vec<WindowId>,
    read: TabId,
    closed: TabId,
    pinned_later: TabId,
    pin: TabId,
    edits: usize,
    _folder: tempfile::TempDir,
}

impl Pair {
    fn new() -> Pair {
        let (folder, here, there) = (tmp(), mac("pc-here"), mac("pc-there"));
        let first = open_win(&here.store, &profile(), None);
        let read = open_in(&here, READ);
        let closed = open_in(&here, "https://open.example/closed");
        let pin_tab = pin_as(&here, "https://pin.example/", TabPin::TILE);
        let second = open_win(&here.store, &profile(), None);
        let pinned_later = open_in(&here, "https://open.example/pinned-later");
        assert!(
            here.store.snapshot().windows[&second]
                .tab_ids
                .contains(&pinned_later)
        );
        open_win(&there.store, &profile(), None);
        let path = pstr(folder.path());
        here.engine.turn_on(&path).unwrap();
        here.cycles(1);
        let patch = ProfilePatch {
            sync_tabs: Some(true),
            ..ProfilePatch::default()
        };
        let act = Action::UpdateProfile {
            profile: profile(),
            patch,
        };
        here.store.dispatch(act).unwrap();
        assert!(here.engine.set_open_tabs_synced(&profile(), true));
        here.cycles(2);
        there.engine.enter_phrase(&path, &here.words()).unwrap();
        for _ in 0..4 {
            there.cycles(1);
            here.cycles(1);
        }
        let away = there.store.snapshot();
        for key in [&read, &closed, &pinned_later, &pin_tab] {
            assert!(!keyed(&away, key).is_empty(), "{key} reached the other Mac");
        }
        Pair {
            here,
            there,
            windows: vec![first, second],
            read,
            closed,
            pinned_later,
            pin: pin_tab,
            edits: 0,
            _folder: folder,
        }
    }

    fn edit_there(&mut self) {
        let before = self.there.store.snapshot();
        let copy = |key: &TabId| keyed(&before, key)[0].id.clone();
        match self.edits {
            0 => {
                let mut next = (*before).clone();
                let tab = Arc::make_mut(&mut next.tabs).get_mut(&copy(&self.read));
                Arc::make_mut(tab.unwrap()).url = NAVIGATED.into();
                self.there.store.replace(next);
                let act = Action::SetTileLetters {
                    tab: copy(&self.pin),
                    letters: Some(LETTERS.into()),
                };
                self.there.store.dispatch(act).unwrap();
            }
            1 => {
                set_pin(&self.there, copy(&self.pin), TabPin::Row);
                let act = Action::CloseTabs {
                    tabs: vec![copy(&self.closed)],
                    last_closes_window: false,
                };
                self.there.store.dispatch(act).unwrap();
            }
            _ => set_pin(&self.there, copy(&self.pinned_later), TabPin::Row),
        }
        self.edits += 1;
        let after = self.there.store.snapshot();
        self.there.engine.note_pin_choices(&before, &after);
        let closes = closed_open_tabs(&before.tab_diff_snapshot(), &after, false);
        self.there.engine.record_open_tab_closes(&closes);
        self.there.cycles(1);
        self.here.cycles(1);
    }

    fn assert_saves_each_tab_once(&self, case: &str) {
        let doc: Value = serde_json::from_str(&self.here.store.snapshot().session_json()).unwrap();
        let mut homes: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for row in doc["tabs"].as_array().unwrap() {
            let [id, window] = ["id", "windowId"].map(|field| row[field].as_str().unwrap());
            homes.entry(id).or_default().push(window);
        }
        for (id, windows) in &homes {
            assert_eq!(windows.len(), 1, "{case}: {id} is saved in {windows:?}");
        }
        for (key, window) in [(&self.read, 0), (&self.pinned_later, 1)] {
            let home = self.windows[window].as_str();
            assert_eq!(homes.get(key.as_str()), Some(&vec![home]), "{case}: {key}");
        }
    }

    fn assert_agreed(&self, case: &str) {
        for (name, m) in [("here", &self.here), ("there", &self.there)] {
            let s = m.store.snapshot();
            let case = format!("{case}, {name}");
            let read = keyed(&s, &self.read);
            assert_eq!(read.len(), 1, "{case}: the open tab has one copy");
            assert_eq!(read[0].url == NAVIGATED, self.edits > 0, "{case}: its page");
            let closed = keyed(&s, &self.closed).len();
            assert_eq!(closed, usize::from(self.edits < 2), "{case}: closed there");
            let pins = keyed(&s, &self.pin);
            assert!(!pins.is_empty(), "{case}: the pin is gone");
            for t in &pins {
                let letters = (self.edits > 0).then_some(LETTERS);
                assert_eq!(t.tile_letters.as_deref(), letters, "{case}: letters");
                let row = t.pin.as_ref().is_some_and(TabPin::is_row);
                assert_eq!(row, self.edits > 1, "{case}: the pin's row");
            }
            let later = keyed(&s, &self.pinned_later);
            assert!(!later.is_empty(), "{case}: the tab pinned later is gone");
            assert!(
                later.iter().all(|t| t.pin.is_some() == (self.edits > 2)),
                "{case}: pinned later"
            );
        }
        let here = self.here.store.snapshot();
        for (key, window) in [(&self.read, 0), (&self.pinned_later, 1)] {
            let window = &self.windows[window];
            assert!(
                keyed(&here, key).iter().any(|t| t.window_id == *window),
                "{case}: {key} left its window"
            );
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    EditThere,
    OpenWindow,
    PrivateLaunch,
}

fn walk(order: &[Step]) {
    let mut pair = Pair::new();
    launch(&mut pair.here, true);
    assert!(pair.here.store.snapshot().windows.is_empty());
    for (i, step) in order.iter().enumerate() {
        match step {
            Step::EditThere => pair.edit_there(),
            Step::OpenWindow => {
                open_win(&pair.here.store, &profile(), Some(READ));
                pair.here.cycles(1);
            }
            Step::PrivateLaunch => launch(&mut pair.here, true),
        }
        pair.assert_saves_each_tab_once(&format!("{:?}", &order[..=i]));
    }
    launch(&mut pair.here, false);
    for _ in 0..3 {
        pair.there.cycles(1);
        pair.here.cycles(1);
    }
    pair.assert_agreed(&format!("{order:?}"));
}

#[test]
fn no_order_of_sync_windows_and_launches_loses_or_doubles_a_saved_tab_or_pin() {
    let steps = [Step::EditThere, Step::OpenWindow, Step::PrivateLaunch];
    let mut orders: Vec<Vec<Step>> = vec![Vec::new()];
    for i in 0..1 + 3 + 9 {
        orders.extend(steps.map(|step| [orders[i].clone(), vec![step]].concat()));
    }
    assert_eq!(orders.len(), 1 + 3 + 9 + 27);
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while let Some(order) = orders.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(why) = std::panic::catch_unwind(|| walk(order)) {
                        let why = why.downcast_ref::<String>().cloned();
                        failures.lock().push(why.unwrap_or_default());
                    }
                }
            });
        }
    });
    let failures = failures.into_inner();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_mac_that_joins_in_a_private_launch_syncs_the_rest_and_claims_its_pins_once_awake() {
    let (folder, mut here, there) = (tmp(), mac("pc-here"), mac("pc-there"));
    let url = "https://pin.example/";
    pin_as(&here, url, TabPin::TILE);
    pin_as(&there, url, TabPin::TILE);
    let path = pstr(folder.path());
    there.engine.turn_on(&path).unwrap();
    there.cycles(2);
    launch(&mut here, true);
    let bookmark = Action::AddBookmark {
        profile: profile(),
        parent: None,
        title: "Synced".into(),
        url: "https://bookmark.example/".into(),
    };
    there.store.dispatch(bookmark).unwrap();
    here.engine.enter_phrase(&path, &there.words()).unwrap();
    for private in [true, false] {
        for _ in 0..3 {
            here.cycles(1);
            there.cycles(1);
        }
        let s = here.store.snapshot();
        assert!(s.is_asleep() && s.tabs.is_empty());
        let mut nodes = s.bookmarks.values().flat_map(|tree| tree.nodes());
        assert!(nodes.any(|node| node.title == "Synced"), "bookmarks sync");
        launch(&mut here, private);
    }
    for _ in 0..3 {
        there.cycles(1);
        here.cycles(1);
    }
    let [ours, theirs] = [&here, &there].map(|m| {
        let s = m.store.snapshot();
        let copies = s.tabs.values().filter(|t| t.url == url);
        copies
            .map(|t| t.pin_key().to_owned())
            .collect::<BTreeSet<_>>()
    });
    assert_eq!((ours.len(), &ours), (1, &theirs), "one pin on both Macs");
}

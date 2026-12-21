use std::collections::BTreeSet;

use serde_json::json;

use super::*;
use crate::actions::{GroupPatch, NewTab, PageUpdate, ProfilePatch};
use crate::docks::{DockEdge, DockOp};
use crate::model::{Frame, Orientation, PageEngine};
use crate::persistence::DataDir;
use crate::persistence::session::{LoadOptions, SESSION};
use crate::profiles::ColorChoice;
use crate::splits::{PaneDirection, SplitSide};
use crate::windows::{Popover, Toast, ToastKind};
use crate::{BookmarkId, BrowserStore};

const NOW: Millis = 1_800_000_000_000;
const ROWS: [&str; 9] = [
    "windows",
    "windowOrder",
    "focusedWindowId",
    "tabs",
    "groups",
    "splits",
    "parkedPins",
    "pinChoices",
    "pinSync",
];

struct Fixture {
    state: BrowserState,
    ids: IdGen,
}

impl Fixture {
    fn act(&mut self, action: Action) -> crate::actions::Outcome {
        let named = format!("{action:?}");
        self.state
            .apply(action, NOW, &self.ids)
            .unwrap_or_else(|problem| panic!("{named}: {problem}"))
    }

    fn open(&mut self, kind: WindowKind) -> WindowId {
        let act = Action::OpenWindow {
            kind,
            profile: None,
            url: None,
            frame: None,
        };
        self.act(act).window.unwrap()
    }

    fn tab(&mut self, window: &WindowId, url: &str) -> TabId {
        let tab = NewTab {
            url: Some(url.into()),
            ..NewTab::default()
        };
        let window = window.clone();
        self.act(Action::NewTab { window, tab }).tab.unwrap()
    }

    fn set(&mut self, key: &str, value: impl serde::Serialize) {
        let patch = SettingsPatch::new().set(key, value);
        let from_sync = false;
        self.act(Action::UpdateSettings { patch, from_sync });
    }
}

fn saved_session() -> String {
    let mut f = Fixture {
        state: BrowserState::from_session(SessionData::fresh(LoadOptions::default()), NOW),
        ids: IdGen::with_launch("saved"),
    };
    let window = f.open(WindowKind::Main);
    let [pin, a, b, c, gone] =
        ["pin", "a", "b", "c", "gone"].map(|name| f.tab(&window, &format!("https://{name}.test/")));
    f.act(Action::SetPin {
        tab: pin,
        pin: Some(TabPin::Row),
    });
    f.act(Action::GroupTabs {
        tabs: vec![a],
        name: "Work".into(),
        pinned: true,
    });
    f.act(Action::SplitTabs {
        tabs: vec![b, c],
        orientation: Orientation::Horizontal,
    });
    f.act(Action::SetTabLayout {
        window: Some(window),
        layout: TabLayout::Top,
    });
    f.act(Action::CloseTabs {
        tabs: vec![gone],
        last_closes_window: false,
    });
    let second = f.open(WindowKind::Main);
    f.tab(&second, "https://second.test/");
    f.state.session_json()
}

fn folder_with(session: &str) -> (tempfile::TempDir, DataDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(SESSION), session).unwrap();
    let data = DataDir::new(dir.path());
    (dir, data)
}

fn loaded(session: &str, private_window_only: bool) -> BrowserState {
    let options = LoadOptions {
        private_window_only,
        ..LoadOptions::default()
    };
    crate::store::load_state(&folder_with(session).1, options, NOW).0
}

fn rows(session: &str) -> Vec<Value> {
    let doc: Value = serde_json::from_str(session).unwrap();
    ROWS.iter().map(|key| doc[key].clone()).collect()
}

fn names_in(source: &str, pattern: char) -> BTreeSet<&str> {
    let name = |line: &str| {
        line.find(|c: char| !c.is_alphanumeric())
            .unwrap_or(line.len())
    };
    source
        .lines()
        .filter_map(|line| match pattern {
            ':' => line.split_once("Action::").map(|(_, rest)| rest),
            _ => line
                .strip_prefix("    ")
                .filter(|l| l.starts_with(char::is_uppercase)),
        })
        .map(|line| &line[..name(line)])
        .collect()
}

#[rustfmt::skip]
fn every_action_that_runs_asleep(f: &mut Fixture) -> Vec<Action> {
    use Action::*;
    let w = f.open(WindowKind::Incognito);
    let [a, b, c, d, e] = ["a", "b", "c", "d", "e"].map(|name| f.tab(&w, &format!("https://private-{name}.test/")));
    let g = f.act(GroupTabs { tabs: vec![a.clone(), e.clone()], name: "G".into(), pinned: false }).group.unwrap();
    let s = f.act(SplitTabs { tabs: vec![b.clone(), c.clone()], orientation: Orientation::Horizontal }).split.unwrap();
    let other = f.open(WindowKind::Incognito);
    let p = f.state.profile_order[0].clone();
    let url = || "https://new.test/".to_owned();
    let title = || "New".to_owned();
    let [folder, mark, second] = [
        AddBookmarkFolder { profile: p.clone(), parent: None, title: title(), index: None },
        AddBookmark { profile: p.clone(), parent: None, title: title(), url: url() },
        AddBookmark { profile: p.clone(), parent: None, title: title(), url: url() },
    ].map(|add| f.act(add).bookmark.unwrap());
    f.act(CreateContainer { profile: p.clone(), name: title(), color: ColorChoice::Preset(ardia_theme::ProfileColor::Plum), icon: None });
    let container = f.state.profiles[&p].containers.last().unwrap().id.clone();
    let download: crate::downloads::Download = serde_json::from_value(json!({"id": "d", "url": url(), "filename": "f", "state": "complete"})).unwrap();
    f.act(UpsertDownload { download: Box::new(download.clone()) });
    let toast = Toast { id: 7, kind: ToastKind::Info, message: title(), action: None, icon: None, created_at: NOW, expires_at: None };
    f.act(PushToast { window: w.clone(), toast: toast.clone() });
    let closed = f.state.closed.tabs[0].id.clone();
    let looks = vec![(folder.clone(), crate::groups::FolderLook { icon: Some("star".into()), color: None })];
    let patch = || SettingsPatch::new().set("defaultPageZoom", 1.25).set("tabLayout", "sidebar").set("autoHideTabs", true);
    let entry = crate::history::HistoryEntry { visits: 1, last_visit: NOW, ..serde_json::from_value(json!({"url": url(), "title": title(), "visits": 1, "lastVisit": NOW})).unwrap() };
    vec![
        OpenWindow { kind: WindowKind::Incognito, profile: None, url: Some(url()), frame: None },
        OpenWindow { kind: WindowKind::LittleArdia, profile: None, url: Some(url()), frame: None },
        OpenBackgroundWindow { kind: WindowKind::Incognito, profile: p.clone(), url: url() },
        CloseWindow { window: w.clone() },
        TearOffTabs { tabs: vec![d.clone()], frame: None },
        FocusWindow { window: w.clone() },
        SetWindowFrame { window: w.clone(), frame: Some(Frame::new(1.0, 2.0, 800.0, 600.0)), maximized: false, fitted: false },
        SetFullScreen { window: w.clone(), on: true, display: None },
        ToggleSidebar { window: w.clone() },
        SetSidebarPeeking { window: w.clone(), peeking: true },
        SetLastTabKeepsWindow { keeps: true },
        SetTabLayout { window: None, layout: TabLayout::Sidebar },
        SetTabLayout { window: Some(w.clone()), layout: TabLayout::Top },
        Dock { window: w.clone(), op: DockOp::Toggle { edge: DockEdge::Left } },
        NewTab { window: w.clone(), tab: crate::actions::NewTab { url: Some(url()), ..Default::default() } },
        ActivateTab { tab: a.clone() },
        SelectTabAt { window: w.clone(), index: Some(0) },
        CycleTab { window: w.clone(), delta: 1 },
        CloseTabs { tabs: vec![a.clone(), d.clone()], last_closes_window: true },
        ForgetTabs { tabs: vec![d.clone()] },
        CancelFreshTab { tab: e.clone(), previous: a.clone() },
        ReopenClosed { window: Some(w.clone()) },
        RestoreClosed { id: closed, window: Some(w.clone()) },
        ClearRecentlyClosed { window: None },
        MoveTab { tab: d.clone(), window: w.clone(), index: 0 },
        MoveTabs { tabs: vec![d.clone()], window: w.clone(), before: Some(a.clone()) },
        SetPin { tab: d.clone(), pin: Some(TabPin::Row) },
        PinTabs { tabs: vec![d.clone()], pin: Some(TabPin::Row) },
        RenameTab { tab: d.clone(), title: Some(title()) },
        SetTabLiveItem { tab: d.clone(), live_item: None, home: None },
        SetTabIcon { tab: d.clone(), icon: Some("star".into()) },
        SetMuted { tab: d.clone(), muted: true },
        SetSiteMuted { tab: d.clone(), muted: true },
        SetZoom { tab: d.clone(), zoom: 1.5 },
        SetEngine { tab: d.clone(), engine: Some(PageEngine::Webkit) },
        MovePage { tab: d.clone(), engine: PageEngine::Webkit },
        MarkPageMade { tab: d.clone(), engine: Some(PageEngine::Chromium) },
        RequestAgain { tab: d.clone() },
        Navigate { tab: d.clone(), input: url() },
        UpdatePage { tab: d.clone(), update: PageUpdate { title: Some(title()), ..Default::default() } },
        SetPrompts { tab: d.clone(), prompts: Vec::new() },
        SleepTabs { tabs: vec![a.clone()] },
        ForgetPages { tabs: vec![a.clone()] },
        DuplicateTab { tab: d.clone(), background: true },
        SelectTabs { window: w.clone(), tabs: vec![a.clone(), d.clone()] },
        ClearUnpinned { window: w.clone() },
        CloseDuplicateTabs { window: w.clone() },
        ArrangeTabs { window: w.clone(), tabs: vec![d.clone(), a.clone()], moved: vec![d.clone()] },
        CleanUpTabs { tabs: vec![d.clone()] },
        TidyTabs { window: w.clone(), profile: None },
        UndoClear { window: w.clone() },
        CreateGroup { tabs: vec![d.clone()], name: title() },
        GroupTabs { tabs: vec![d.clone()], name: title(), pinned: false },
        UpdateGroup { group: g.clone(), patch: GroupPatch { name: Some(title()), ..Default::default() } },
        AddToGroup { group: g.clone(), tabs: vec![d.clone()] },
        DropIntoGroup { group: g.clone(), tabs: vec![d.clone()] },
        RemoveFromGroups { tabs: vec![a.clone()] },
        Ungroup { group: g.clone() },
        CloseGroup { group: g.clone() },
        DeleteGroup { group: g.clone() },
        DuplicateGroup { group: g.clone() },
        NewNestedGroup { parent: g.clone() },
        MoveGroupToWindow { group: g.clone(), window: other },
        MoveGroup { group: g, before: None, pinned: false, parent: None },
        SplitTabs { tabs: vec![a.clone(), d.clone()], orientation: Orientation::Vertical },
        OpenSplitPane { window: w.clone(), side: SplitSide::Right, url: Some(url()) },
        RemoveFromSplit { tab: b.clone() },
        Unsplit { split: s.clone() },
        SwapPanes { a: b.clone(), b: c.clone() },
        ResizeSplit { split: s.clone(), sizes: vec![0.3, 0.7] },
        RestackSplit { split: s.clone(), stack_sizes: [0.5, 0.5] },
        FlipSplit { split: s.clone() },
        ReverseSplit { split: s },
        FocusPane { window: w.clone(), delta: 1 },
        MovePane { tab: b.clone(), direction: PaneDirection::Right },
        DropIntoSplit { tab: d.clone(), anchor: b.clone(), side: SplitSide::Right },
        SplitLinkTab { tab: d.clone(), page: a.clone() },
        ReplaceSplitPane { pane: b.clone(), tab: d.clone() },
        PutTabInPane { pane: b.clone(), tab: d.clone() },
        RemoveEmptySplitPane { tab: b },
        CreateProfile { name: title(), color: None, icon: None },
        CreateProfileAs { id: ProfileId::new("made"), name: title(), color: None, icon: None },
        UpdateProfile { profile: p.clone(), patch: ProfilePatch { name: Some(title()), share_top_apps: Some(true), ..Default::default() } },
        ReorderProfiles { order: vec![p.clone()] },
        CreateContainer { profile: p.clone(), name: title(), color: ColorChoice::Preset(ardia_theme::ProfileColor::Plum), icon: None },
        UpdateContainer { profile: p.clone(), container, name: "Renamed".into(), color: ColorChoice::Preset(ardia_theme::ProfileColor::Plum), icon: None },
        SetSyncMark { mark: "mark".into() },
        ForgetSyncRetired { profiles: vec!["gone".into()] },
        RememberFolderLooks { looks },
        ForgetFolderLooks { engine: String::new(), folders: vec![folder.clone()] },
        UpdateSettings { patch: patch(), from_sync: false },
        ApplySyncedSettings { patch: patch(), choice_revisions: Vec::new() },
        InferSettings { patch: patch() },
        SetShortcut { id: "newTab".into(), shortcut: None },
        ResetShortcut { id: "newTab".into() },
        SetFind { tab: d.clone(), find: crate::tabs::FindState { open: true, ..Default::default() } },
        SetPopover { window: w.clone(), popover: Some(Popover::Zoom) },
        SetCommandBar { window: w.clone(), state: Default::default() },
        OpenPeek { window: w.clone(), url: url(), source: Some(d.clone()) },
        OpenPeekAt { window: w.clone(), url: url(), source: Some(d), click_px: [1.0, 1.0] },
        ClosePeek { window: w.clone() },
        PromotePeek { window: w.clone() },
        PromotePeekBehind { window: w.clone() },
        PushToast { window: w.clone(), toast },
        DismissToast { window: w, id: 7 },
        UpsertDownload { download: Box::new(download) },
        RemoveDownload { id: "d".into() },
        NoteEngineDownloadsListed { profile: p.to_string(), through: 1.0 },
        ForgetEngineRemovals { ids: vec!["d".into()] },
        ClearDownloads { window: None },
        RecordVisit { profile: p.clone(), url: url(), title: title(), favicon: None },
        UpdateVisit { profile: p.clone(), url: url(), title: title(), favicon: None },
        RemoveHistory { profile: p.clone(), url: url() },
        RemoveHistoryPages { profile: p.clone(), urls: vec![url()] },
        ClearHistory { profile: p.clone(), since: None, until: NOW },
        RecordTypedRedirect { profile: p.clone(), url: "new.test".into(), target_url: url(), title: title(), favicon: None, counts_visit: true },
        ReplaceHistory { profile: p.clone(), entries: vec![entry] },
        AddBookmark { profile: p.clone(), parent: None, title: title(), url: url() },
        AddBookmarkAt { profile: p.clone(), parent: None, index: None, title: title(), url: url() },
        AddBookmarkFolder { profile: p.clone(), parent: None, title: title(), index: None },
        MoveBookmark { profile: p.clone(), id: mark.clone(), parent: folder.clone(), index: None },
        MoveBookmarks { profile: p.clone(), ids: vec![mark.clone()], parent: folder, index: None },
        RenameBookmark { profile: p.clone(), id: mark.clone(), title: title() },
        UpdateBookmark { profile: p.clone(), id: mark.clone(), title: Some(title()), url: None },
        RemoveBookmark { profile: p.clone(), id: mark },
        RemoveBookmarks { profile: p.clone(), ids: vec![second] },
        RestoreBookmarks { profile: p, removed: Default::default() },
        SetAirTraffic { config: Default::default() },
    ]
}

#[test]
fn no_action_that_runs_asleep_changes_a_saved_row_or_wakes_for_a_private_window() {
    let session = saved_session();
    let was = rows(&session);
    let mut f = Fixture {
        state: loaded(&session, true),
        ids: IdGen::with_launch("asleep"),
    };
    let actions = every_action_that_runs_asleep(&mut f);
    let source = include_str!("../../actions/action.rs");
    let list = source.split("fn runs_asleep").nth(1).unwrap();
    let list = &list[..list.find("\n    }\n").unwrap()];
    let debugged: Vec<String> = actions.iter().map(|a| format!("Action::{a:?}")).collect();
    let sampled = debugged.join("\n");
    assert_eq!(
        names_in(&sampled, ':'),
        names_in(list, ':'),
        "every action that runs asleep needs a sample here"
    );
    let variants = source.split("pub enum Action {").nth(1).unwrap();
    let variants = names_in(&variants[..variants.find("\n}\n").unwrap()], ' ');
    assert!(names_in(list, ':').is_subset(&variants) && variants.len() > 150);
    let mut problems = Vec::new();
    for (action, named) in actions.into_iter().zip(debugged) {
        assert!(action.runs_asleep());
        let mut after = f.state.clone();
        if let Err(problem) = after.apply(action, NOW, &f.ids) {
            problems.push(format!("refused, {problem}: {named}"));
            continue;
        }
        if !after.is_asleep() {
            problems.push(format!("woke the session: {named}"));
            continue;
        }
        let saved = after.session_json();
        for (key, (was, now)) in ROWS.iter().zip(was.iter().zip(rows(&saved))) {
            if *was != now {
                problems.push(format!("changed {key} in the file: {named}"));
            }
        }
        let awake = after.awake(NOW).unwrap().session_json();
        if awake != loaded(&saved, false).session_json() {
            problems.push(format!("wakes to another session than a restart: {named}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn an_action_nobody_classified_wakes_the_session_before_it_runs() {
    let session = saved_session();
    let state = loaded(&session, true);
    let ids = IdGen::with_launch("asleep");
    assert!(state.windows.is_empty() && state.tabs.is_empty());
    let profile = state.profile_order[0].clone();
    let tab = loaded(&session, false)
        .tabs
        .values()
        .next()
        .unwrap()
        .id
        .clone();
    for (action, wakes) in [
        (Action::OpenLastWindowOrNew, true),
        (
            Action::TidyPins {
                window: WindowId::new("gone"),
            },
            false,
        ),
        (
            Action::SetTileLetters {
                tab,
                letters: Some("AB".into()),
            },
            true,
        ),
        (Action::DeleteProfile { profile }, false),
    ] {
        assert!(state.must_wake_for(&action), "{action:?}");
        let mut after = state.clone();
        let done = after.apply(action.clone(), NOW, &ids);
        assert_eq!(!after.is_asleep(), wakes, "{action:?}: {done:?}");
        assert_eq!(after.windows.len(), if wakes { 2 } else { 0 }, "{action:?}");
    }
}

#[test]
fn a_regular_window_brings_the_saved_ones_back_and_settings_follow_them() {
    let session = saved_session();
    for quits_first in [false, true] {
        let mut f = Fixture {
            state: loaded(&session, true),
            ids: IdGen::with_launch("asleep"),
        };
        let private = f.open(WindowKind::Incognito);
        f.set("defaultPageZoom", 1.25);
        f.set("tabLayout", "sidebar");
        if quits_first {
            f.state = loaded(&f.state.session_json(), true);
        }
        f.act(Action::OpenLastWindowOrNew);
        assert!(!f.state.is_asleep());
        assert_eq!(f.state.windows.contains_key(&private), !quits_first);
        let regular: Vec<_> = f
            .state
            .windows
            .values()
            .filter(|w| w.kind.is_saved())
            .collect();
        assert_eq!(regular.len(), 2);
        assert!(
            regular.iter().all(|w| w.tab_layout.is_none()),
            "the chosen layout"
        );
        let ordinary = loaded(&session, false);
        for (id, tab) in ordinary.tabs.iter() {
            let now = &f.state.tabs[id];
            assert_eq!(
                (&now.url, &now.window_id, &now.pin),
                (&tab.url, &tab.window_id, &tab.pin)
            );
            assert!(
                (now.zoom - 1.25).abs() < 1e-3,
                "{id} follows the new default zoom"
            );
        }
        assert_eq!(f.state.groups, ordinary.groups);
        assert_eq!(f.state.splits, ordinary.splits);
        assert!(f.state.persisted.extra.get(ROWS_LAST_SETTINGS).is_none());
    }
}

fn open_store(data: &DataDir) -> BrowserStore {
    let options = LoadOptions {
        private_window_only: true,
        ..LoadOptions::default()
    };
    BrowserStore::open(data.clone(), options).unwrap().0
}

#[test]
fn a_kill_during_the_save_that_wakes_the_session_leaves_the_old_file_or_the_whole_new_one() {
    use crate::persistence::{pause_next_admitted_rename_in, pause_next_rename_in};
    let session = saved_session();
    let wait = std::time::Duration::from_secs(20);
    let on_disk = |data: &DataDir| std::fs::read_to_string(data.root().join(SESSION)).unwrap();
    for pause in [pause_next_rename_in, pause_next_admitted_rename_in] {
        let (_dir, data) = folder_with(&session);
        let store = open_store(&data);
        let private = |url: &str| Action::OpenWindow {
            kind: WindowKind::Incognito,
            profile: None,
            url: Some(url.into()),
            frame: None,
        };
        store.dispatch(private("https://private.test/")).unwrap();
        assert!(store.flush(wait));
        assert_eq!(on_disk(&data), session, "private browsing rewrites nothing");
        let (reached, resume) = pause(data.root());
        store.dispatch(Action::OpenLastWindowOrNew).unwrap();
        store.flush_soon();
        reached
            .recv_timeout(wait)
            .expect("the save reached its rename");
        assert_eq!(
            on_disk(&data),
            session,
            "killed here, the old file is whole"
        );
        resume.send(()).unwrap();
        assert!(store.flush(wait));
        let after = loaded(&on_disk(&data), false);
        let before = loaded(&session, false);
        assert_eq!(after.window_order, before.window_order);
        assert_eq!(after.tabs.len(), before.tabs.len());
        assert!(!on_disk(&data).contains("private.test"));
    }
}

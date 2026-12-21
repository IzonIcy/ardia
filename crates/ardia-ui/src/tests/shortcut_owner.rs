use ardia_state::TabId;
use gpui::{TestAppContext, VisualTestContext, point, px};

use super::support::{Browser, activate, advance_frames as frames, send_and_park as send};
use crate::msg::{MenuTarget, Msg};

#[derive(Clone, Copy, Debug)]
enum Event {
    AddressOpens,
    FindOpens,
    SearchTabsOpens,
    EscapeCloses,
    FocusBlurs,
    FocusedControlUnmounts,
    TabSwitches,
    MenuOpens,
    WindowLeaves,
    WindowReturns,
}

const EVENTS: [Event; 10] = [
    Event::AddressOpens,
    Event::FindOpens,
    Event::SearchTabsOpens,
    Event::EscapeCloses,
    Event::FocusBlurs,
    Event::FocusedControlUnmounts,
    Event::TabSwitches,
    Event::MenuOpens,
    Event::WindowLeaves,
    Event::WindowReturns,
];

fn every_run_of(length: usize, symbols: usize) -> Vec<usize> {
    fn extend(
        at: usize,
        period: usize,
        length: usize,
        symbols: usize,
        word: &mut Vec<usize>,
        sequence: &mut Vec<usize>,
    ) {
        if at > length {
            if length.is_multiple_of(period) {
                sequence.extend_from_slice(&word[1..=period]);
            }
            return;
        }
        word[at] = word[at - period];
        extend(at + 1, period, length, symbols, word, sequence);
        for symbol in word[at - period] + 1..symbols {
            word[at] = symbol;
            extend(at + 1, at, length, symbols, word, sequence);
        }
    }
    let mut sequence = Vec::new();
    extend(
        1,
        1,
        length,
        symbols,
        &mut vec![0; length + 1],
        &mut sequence,
    );
    sequence.extend_from_within(..length - 1);
    sequence
}

fn happen(browser: &Browser, cx: &mut TestAppContext, event: Event, tabs: &[TabId; 2]) {
    match event {
        Event::AddressOpens => browser.keys(cx, "ctrl-l"),
        Event::FindOpens => browser.keys(cx, "ctrl-f"),
        Event::SearchTabsOpens => browser.run(cx, "searchTabs"),
        Event::EscapeCloses => browser.keys(cx, "escape"),
        Event::FocusBlurs => browser.update(cx, |_, window, cx| window.blur(cx)),
        Event::FocusedControlUnmounts => browser.update(cx, |_, window, cx| {
            window.focus(&cx.focus_handle(), cx);
        }),
        Event::TabSwitches => {
            let other = tabs.iter().find(|tab| **tab != browser.active());
            browser.activate_tab(cx, other.expect("two tabs are open"));
        }
        Event::MenuOpens => send(
            browser,
            cx,
            Msg::Menu(Some((
                MenuTarget::Tab(tabs[0].clone()),
                point(px(60.), px(80.)),
            ))),
        ),
        Event::WindowLeaves => {
            VisualTestContext::from_window(browser.handle.into(), cx).deactivate_window();
        }
        Event::WindowReturns => activate(cx, browser.handle.into()),
    }
}

#[gpui::test]
fn every_run_of_three_focus_changes_leaves_the_windows_shortcuts_working(cx: &mut TestAppContext) {
    let browser = Browser::open_on_with(cx, ardia_state::platform::Platform::Windows, |host| {
        host.enable_viewless_page_slots();
    });
    activate(cx, browser.handle.into());
    let tabs = [
        browser.new_tab(cx, "https://first.example/"),
        browser.new_tab(cx, "https://second.example/"),
    ];
    let runs = every_run_of(3, EVENTS.len());
    assert_eq!(runs.len(), EVENTS.len().pow(3) + 2);
    let mut trace = Vec::new();
    for event in runs.into_iter().map(|index| EVENTS[index]) {
        trace.push(event);
        happen(&browser, cx, event, &tabs);
        frames(&browser, cx, 1);
        let recent = &trace[trace.len().saturating_sub(4)..];
        browser.update(cx, |_, window, cx| {
            let contexts = window.context_stack();
            for key in ["ctrl-t", "ctrl-w", "ctrl-l", "ctrl-tab"] {
                let keystroke = gpui::Keystroke::parse(key).unwrap();
                assert!(
                    crate::keybindings::reserved_command_for(&keystroke, &contexts, cx).is_some(),
                    "{key} is dead after {recent:?}, with focus on {contexts:?}"
                );
            }
        });
    }
}

#[gpui::test]
fn settings_shortcuts_survive_focus_leaving_every_control(cx: &mut TestAppContext) {
    let host = crate::MockUiHost::fresh();
    let window = cx.update(|cx| {
        crate::bind_global_keybindings(cx);
        crate::open_settings_window(host, cx).expect("Settings opens")
    });
    cx.run_until_parked();
    window
        .update(cx, |_, window, cx| {
            window.blur(cx);
            let contexts = window.context_stack();
            assert!(
                contexts
                    .iter()
                    .any(|entry| entry.contains("SettingsWindow")),
                "a menu that closes without a control to return to leaves {contexts:?}"
            );
        })
        .unwrap();
}

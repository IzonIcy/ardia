use ardia_state::TabId;
use gpui::{TestAppContext, VisualTestContext, point, px};

use super::support::{Browser, activate, advance_frames as frames, send_and_park as send};
use crate::mock::keyboard::KeyboardHolder;
use crate::msg::{MenuTarget, Msg};

const HELD_PRESS_FRAMES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    PageClicked,
    AddressPressed,
    SidebarPressed,
    AddressKey,
    FindKey,
    SearchTabs,
    Escape,
    TabSwitched,
    MenuOpened,
    WindowLeft,
    WindowReturned,
}

const EVENTS: [Event; 11] = [
    Event::PageClicked,
    Event::AddressPressed,
    Event::SidebarPressed,
    Event::AddressKey,
    Event::FindKey,
    Event::SearchTabs,
    Event::Escape,
    Event::TabSwitched,
    Event::MenuOpened,
    Event::WindowLeft,
    Event::WindowReturned,
];

fn every_run_of_three(symbols: usize) -> Vec<usize> {
    let mut seen = std::collections::HashSet::new();
    let mut sequence = vec![0, 0];
    while let Some(next) = (0..symbols).rev().find(|next| {
        let run = [
            sequence[sequence.len() - 2],
            sequence[sequence.len() - 1],
            *next,
        ];
        seen.insert(run)
    }) {
        sequence.push(next);
    }
    assert_eq!(seen.len(), symbols.pow(3));
    sequence
}

struct Desk {
    browser: Browser,
    tabs: [TabId; 2],
}

impl Desk {
    fn open(cx: &mut TestAppContext) -> Self {
        let browser = Browser::open_on_with(cx, ardia_state::platform::Platform::Windows, |host| {
            host.enable_viewless_page_slots();
        });
        activate(cx, browser.handle.into());
        let tabs = [
            browser.new_tab(cx, "https://first.example/"),
            browser.new_tab(cx, "https://second.example/"),
        ];
        browser.redraw(cx);
        browser.settle_rows(cx);
        frames(&browser, cx, 4);
        Self { browser, tabs }
    }

    fn window_deactivates(&self, cx: &mut TestAppContext) {
        VisualTestContext::from_window(self.browser.handle.into(), cx).deactivate_window();
    }

    fn window_activates(&self, cx: &mut TestAppContext) {
        self.browser.host.give_keyboard_to(KeyboardHolder::Ardia);
        activate(cx, self.browser.handle.into());
    }

    fn page_clicked(&self, cx: &mut TestAppContext) {
        self.window_deactivates(cx);
        self.browser.host.give_keyboard_to(KeyboardHolder::Page);
    }

    fn pressed(&self, cx: &mut TestAppContext, selector: &'static str) {
        let Some(at) = self
            .browser
            .bounds(cx, selector)
            .map(|drawn| drawn.center())
        else {
            return;
        };
        self.window_activates(cx);
        let mut visual = self.browser.visual(cx);
        visual.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::none());
        frames(&self.browser, cx, HELD_PRESS_FRAMES);
        let mut visual = self.browser.visual(cx);
        visual.simulate_mouse_up(at, gpui::MouseButton::Left, gpui::Modifiers::none());
        visual.run_until_parked();
    }

    fn keys_reach_ardia(&self, cx: &mut TestAppContext) -> bool {
        self.active(cx) || !self.browser.host.page_has_keyboard()
    }

    fn active(&self, cx: &mut TestAppContext) -> bool {
        self.browser
            .update(cx, |_, window, _| window.is_window_active())
    }

    fn happen(&self, cx: &mut TestAppContext, event: Event) {
        let browser = &self.browser;
        match event {
            Event::PageClicked => self.page_clicked(cx),
            Event::AddressPressed => self.pressed(cx, "url-field"),
            Event::SidebarPressed => self.pressed(cx, "sidebar-empty"),
            Event::AddressKey | Event::FindKey | Event::SearchTabs | Event::Escape
                if !self.keys_reach_ardia(cx) => {}
            Event::AddressKey => browser.keys(cx, "ctrl-l"),
            Event::FindKey => browser.keys(cx, "ctrl-f"),
            Event::SearchTabs => browser.run(cx, "searchTabs"),
            Event::Escape => browser.keys(cx, "escape"),
            Event::TabSwitched => {
                let other = self.tabs.iter().find(|tab| **tab != browser.active());
                browser.activate_tab(cx, other.expect("two tabs are open"));
            }
            Event::MenuOpened => {
                self.window_activates(cx);
                send(
                    browser,
                    cx,
                    Msg::Menu(Some((
                        MenuTarget::Tab(self.tabs[0].clone()),
                        point(px(60.), px(80.)),
                    ))),
                );
            }
            Event::WindowLeft => {
                self.window_deactivates(cx);
                browser.host.give_keyboard_to(KeyboardHolder::Ardia);
            }
            Event::WindowReturned => self.window_activates(cx),
        }
        frames(browser, cx, 4);
    }

    fn check(&self, cx: &mut TestAppContext, trace: &[Event]) {
        let recent = &trace[trace.len().saturating_sub(4)..];
        let (active, control) = self.browser.update(cx, |view, window, cx| {
            let focused = window.focused(cx);
            (
                window.is_window_active(),
                focused.is_some_and(|focused| focused != gpui::Focusable::focus_handle(view, cx)),
            )
        });
        if active && control {
            assert!(
                !self.browser.host.page_has_keyboard(),
                "one of Ardia's controls has focus and the page hears the typing after {recent:?}"
            );
        }
    }
}

#[gpui::test]
fn typing_after_a_held_press_on_the_address_bar_never_reaches_the_page(cx: &mut TestAppContext) {
    let desk = Desk::open(cx);
    desk.page_clicked(cx);
    desk.pressed(cx, "url-field");
    assert!(
        desk.browser.view(cx, |view| view.panel.is_open()),
        "a click on the address opens the bar"
    );
    frames(&desk.browser, cx, 4);
    assert!(
        !desk.browser.host.page_has_keyboard(),
        "the page took the keyboard back while the button was down, and the bar never asked for it (#12968)"
    );
}

#[gpui::test]
fn find_takes_the_keyboard_from_the_page_before_typing(cx: &mut TestAppContext) {
    let desk = Desk::open(cx);
    let tab = desk.browser.active();
    desk.browser.host.give_keyboard_to(KeyboardHolder::Page);
    desk.browser.keys(cx, "ctrl-f");
    frames(&desk.browser, cx, 1);
    assert!(!desk.browser.host.page_has_keyboard());
    desk.browser.typed(cx, "needle");
    let state = desk.browser.state();
    assert_eq!(state.tab(tab.as_str()).unwrap().live.find.query, "needle");
}

#[gpui::test]
fn no_run_of_three_events_leaves_a_focused_control_without_the_keyboard(cx: &mut TestAppContext) {
    let desk = Desk::open(cx);
    let mut trace = Vec::new();
    for event in every_run_of_three(EVENTS.len())
        .into_iter()
        .map(|index| EVENTS[index])
    {
        trace.push(event);
        desk.happen(cx, event);
        desk.check(cx, &trace);
    }
}

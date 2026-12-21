use super::*;
use crate::actions::Tx;
use crate::ids::IdGen;
use crate::settings::SettingsPatch;

#[derive(Clone, Debug)]
pub struct AsleepSession {
    saved: Arc<SessionData>,
    everything_else: Arc<str>,
    pub(crate) layout_chosen: bool,
}

impl BrowserState {
    pub fn asleep_from(saved: SessionData, now: Millis) -> (BrowserState, usize) {
        if saved.windows.is_empty() {
            return Self::hydrate(saved, now);
        }
        let without_windows = SessionData {
            windows: IndexMap::new(),
            window_order: Vec::new(),
            tabs: IndexMap::new(),
            groups: IndexMap::new(),
            splits: IndexMap::new(),
            parked_pins: IndexMap::new(),
            pin_choices: Fields::new(),
            pin_sync: Fields::new(),
            ..saved.clone()
        };
        let (mut state, discarded) = Self::hydrate(without_windows, now);
        state.asleep = Some(AsleepSession {
            everything_else: state.saved_apart_from_windows().into(),
            saved: Arc::new(saved),
            layout_chosen: false,
        });
        (state, discarded)
    }

    pub fn is_asleep(&self) -> bool {
        self.asleep.is_some()
    }

    pub fn has_nothing_to_save(&self) -> bool {
        self.asleep.as_ref().is_some_and(|asleep| {
            !asleep.layout_chosen && *asleep.everything_else == *self.saved_apart_from_windows()
        })
    }

    fn saved_apart_from_windows(&self) -> String {
        BrowserState {
            last_profile_id: None,
            ..self.clone()
        }
        .session_json()
    }

    pub(crate) fn reaches_the_sleeping_session(&self, before: &BrowserState) -> bool {
        self.is_asleep()
            && (self.windows.values().any(|w| w.kind.is_saved())
                || !self.persisted.parked_pins.is_empty()
                || before.profiles.iter().any(|(id, was)| {
                    self.profiles
                        .get(id)
                        .is_none_or(|p| p.containers.len() < was.containers.len())
                }))
    }

    pub fn awake(&self, now: Millis, ids: &IdGen) -> Option<BrowserState> {
        let BrowserState {
            profiles,
            profile_order,
            windows,
            window_order,
            focus_order,
            tabs,
            groups,
            splits,
            closed,
            settings,
            settings_meta,
            last_profile_id: _,
            downloads,
            history,
            bookmarks,
            typed_redirects,
            air_traffic,
            cleared,
            private_site_mutes,
            persisted,
            deselected,
            last_tab_keeps_window,
            frozen_count,
            asleep,
            lookups: _,
        } = self.clone();
        let asleep = asleep?;
        let mut data = (*asleep.saved).clone();
        data.profiles = profiles
            .iter()
            .map(|(id, p)| (id.clone(), (**p).clone()))
            .collect();
        data.profile_order = (*profile_order).clone();
        data.closed = (*closed).clone();
        data.orphaned_profile_data = persisted.orphaned_profile_data.clone();
        data.extra = persisted.extra.clone();
        let changed = asleep.settings_changed_to(&settings);
        data.settings.restore_session = settings.restore_session;
        data.settings.restore_tabs_unloaded = settings.restore_tabs_unloaded;
        let (mut next, _) = Self::hydrate(data, now);
        Tx::new(&mut next, now, ids).update_settings(&changed, false);
        Arc::make_mut(&mut next.windows)
            .extend(windows.iter().map(|(k, v)| (k.clone(), v.clone())));
        Arc::make_mut(&mut next.window_order).extend(window_order.iter().cloned());
        Arc::make_mut(&mut next.focus_order).splice(0..0, focus_order.iter().cloned());
        Arc::make_mut(&mut next.tabs).extend(tabs.iter().map(|(k, v)| (k.clone(), v.clone())));
        Arc::make_mut(&mut next.groups).extend(groups.iter().map(|(k, v)| (k.clone(), v.clone())));
        Arc::make_mut(&mut next.splits).extend(splits.iter().map(|(k, v)| (k.clone(), v.clone())));
        next.frozen_count += frozen_count;
        Some(BrowserState {
            settings,
            settings_meta,
            downloads,
            history,
            bookmarks,
            typed_redirects,
            air_traffic,
            cleared,
            private_site_mutes,
            deselected,
            last_tab_keeps_window,
            ..next
        })
    }
}

impl AsleepSession {
    fn settings_changed_to(&self, now: &Settings) -> SettingsPatch {
        let (was, now) = (to_json(&self.saved.settings), to_json(now));
        let mut patch = SettingsPatch::new();
        for (key, value) in now.as_object().into_iter().flatten() {
            if was.get(key) != Some(value) || (self.layout_chosen && key == "tabLayout") {
                patch = patch.set(key, value);
            }
        }
        patch
    }
}

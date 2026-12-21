use super::*;
use crate::actions::{Action, Tx};
use crate::ids::IdGen;
use crate::settings::SettingsPatch;

const ROWS_LAST_SETTINGS: &str = "rowsLastSettings";
const READ_AT_LAUNCH: [&str; 2] = ["restoreSession", "restoreTabsUnloaded"];

#[derive(Clone, Debug)]
pub struct AsleepSession {
    saved: Arc<SessionData>,
    pub(crate) layout_chosen: bool,
}

impl BrowserState {
    pub fn asleep_from(saved: SessionData, now: Millis) -> (BrowserState, usize) {
        if saved.windows.is_empty() {
            return Self::restored(saved, now);
        }
        let without_rows = SessionData {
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
        let (mut state, discarded) = Self::hydrate(without_rows, now);
        let mut asleep = AsleepSession {
            saved: Arc::new(SessionData {
                settings: (*state.settings).clone(),
                ..saved
            }),
            layout_chosen: false,
        };
        asleep.saved = Arc::new(asleep.data_beside(&state));
        state.asleep = Some(asleep);
        (state, discarded)
    }

    pub fn restored(mut data: SessionData, now: Millis) -> (BrowserState, usize) {
        let Some(Value::Object(before)) = data.extra.shift_remove(ROWS_LAST_SETTINGS) else {
            return Self::hydrate(data, now);
        };
        let (settings, meta) = (data.settings.clone(), data.settings_meta.clone());
        let mut patch = SettingsPatch::new();
        for (key, was) in &before {
            if let Some(value) = settings.get(key)
                && data.settings.set(key, was).is_ok()
            {
                patch = patch.set(key, value);
            }
        }
        let (mut state, discarded) = Self::hydrate(data, now);
        let ids = IdGen::with_launch(crate::ids::to_base36(now.max(0) as u64));
        Tx::new(&mut state, now, &ids).update_settings(&patch, false);
        state.settings = Arc::new(settings);
        state.settings_meta = Arc::new(meta);
        (state, discarded)
    }

    pub fn is_asleep(&self) -> bool {
        self.asleep.is_some()
    }

    pub(crate) fn has_nothing_to_save(&self) -> bool {
        self.asleep
            .as_ref()
            .is_some_and(|asleep| asleep.data_beside(self) == *asleep.saved)
    }

    pub(crate) fn as_saved(&self) -> Option<BrowserState> {
        let asleep = self.asleep.as_ref()?;
        Some(Self::with_rows_as_saved(asleep.data_beside(self)))
    }

    fn with_rows_as_saved(data: SessionData) -> BrowserState {
        fn shared<K, V, M: FromIterator<(K, Arc<V>)>>(rows: IndexMap<K, V>) -> Arc<M> {
            Arc::new(rows.into_iter().map(|(k, v)| (k, Arc::new(v))).collect())
        }
        BrowserState {
            profiles: shared(data.profiles),
            profile_order: Arc::new(data.profile_order),
            windows: shared(data.windows),
            window_order: Arc::new(data.window_order),
            focus_order: Arc::new(data.focused_window_id.into_iter().collect()),
            tabs: shared(data.tabs),
            groups: shared(data.groups),
            splits: shared(data.splits),
            closed: Arc::new(data.closed),
            settings: Arc::new(data.settings),
            settings_meta: Arc::new(data.settings_meta),
            last_profile_id: data.last_profile_id,
            persisted: Arc::new(Persisted {
                orphaned_profile_data: data.orphaned_profile_data,
                parked_pins: data.parked_pins,
                pin_choices: data.pin_choices,
                pin_sync: data.pin_sync,
                top_apps_merged: data.top_apps_merged,
                extra: data.extra,
                row_tables: data.row_tables,
            }),
            ..BrowserState::default()
        }
    }

    pub(crate) fn must_wake_for(&self, action: &Action) -> bool {
        self.is_asleep() && !action.runs_asleep()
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

    pub fn awake(&self, now: Millis) -> Option<BrowserState> {
        let BrowserState {
            profiles: _,
            profile_order: _,
            windows,
            window_order,
            focus_order,
            tabs,
            groups,
            splits,
            closed: _,
            settings: _,
            settings_meta: _,
            last_profile_id: _,
            downloads,
            history,
            bookmarks,
            typed_redirects,
            air_traffic,
            cleared,
            private_site_mutes,
            persisted: _,
            deselected,
            last_tab_keeps_window,
            frozen_count,
            asleep,
            lookups: _,
        } = self.clone();
        let (mut next, _) = Self::restored(asleep?.data_beside(self), now);
        for (id, window) in windows.iter() {
            Arc::make_mut(&mut next.windows).insert(id.clone(), Arc::clone(window));
        }
        Arc::make_mut(&mut next.window_order).extend(window_order.iter().cloned());
        Arc::make_mut(&mut next.focus_order).splice(0..0, focus_order.iter().cloned());
        for (id, tab) in tabs.iter() {
            Arc::make_mut(&mut next.tabs).insert(id.clone(), Arc::clone(tab));
        }
        for (id, group) in groups.iter() {
            Arc::make_mut(&mut next.groups).insert(id.clone(), Arc::clone(group));
        }
        for (id, split) in splits.iter() {
            Arc::make_mut(&mut next.splits).insert(id.clone(), Arc::clone(split));
        }
        next.frozen_count += frozen_count;
        Some(BrowserState {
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
    fn data_beside(&self, state: &BrowserState) -> SessionData {
        let mut extra = state.persisted.extra.clone();
        let (was, now) = (to_json(&self.saved.settings), to_json(&*state.settings));
        let mut before = match extra.shift_remove(ROWS_LAST_SETTINGS) {
            Some(Value::Object(before)) => before,
            _ => Map::new(),
        };
        for (key, value) in was.as_object().into_iter().flatten() {
            let chosen_again = self.layout_chosen && key == "tabLayout";
            if (now.get(key) != Some(value) || chosen_again)
                && !READ_AT_LAUNCH.contains(&key.as_str())
                && !before.contains_key(key)
            {
                before.insert(key.clone(), value.clone());
            }
        }
        if !before.is_empty() {
            extra.insert(ROWS_LAST_SETTINGS.to_owned(), Value::Object(before));
        }
        SessionData {
            profiles: state
                .profiles
                .iter()
                .map(|(id, p)| (id.clone(), (**p).clone()))
                .collect(),
            profile_order: (*state.profile_order).clone(),
            orphaned_profile_data: state.persisted.orphaned_profile_data.clone(),
            settings: (*state.settings).clone(),
            settings_meta: (*state.settings_meta).clone(),
            closed: (*state.closed).clone(),
            extra,
            ..(*self.saved).clone()
        }
    }
}

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use gpui::{Context, SharedString};

use super::{Island, notices::QUIET};
use crate::{TrailEntry, TrailId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Binding {
    id: TrailId,
    plugin: SharedString,
    page: Option<SharedString>,
}

pub(super) type Bindings = HashMap<SharedString, Option<Binding>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrailTarget {
    key: SharedString,
    binding: Binding,
}

impl TrailTarget {
    pub fn id(&self) -> &TrailId {
        &self.binding.id
    }

    pub fn key(&self) -> &SharedString {
        &self.key
    }

    pub fn plugin(&self) -> &SharedString {
        &self.binding.plugin
    }

    pub fn page(&self) -> Option<&SharedString> {
        self.binding.page.as_ref()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TrailRoute {
    Legacy,
    Bound(TrailTarget),
    Rejected,
}

impl Island {
    pub fn set_trail(&mut self, trail: Vec<TrailEntry>, cx: &mut Context<Self>) {
        self.replace_trail(trail, None, cx);
    }

    pub fn set_bound_trail(&mut self, entries: Vec<(TrailEntry, TrailId)>, cx: &mut Context<Self>) {
        let mut trail = Vec::with_capacity(entries.len());
        let mut bindings = Bindings::with_capacity(entries.len());
        for (entry, id) in entries {
            if entry.key != QUIET {
                bindings
                    .entry(entry.key.clone())
                    .and_modify(|slot| *slot = None)
                    .or_insert_with(|| {
                        Some(Binding {
                            id,
                            plugin: entry.plugin.clone(),
                            page: entry.page.clone(),
                        })
                    });
            }
            trail.push(entry);
        }
        self.replace_trail(trail, Some(bindings), cx);
    }

    fn replace_trail(
        &mut self,
        trail: Vec<TrailEntry>,
        bindings: Option<Bindings>,
        cx: &mut Context<Self>,
    ) {
        self.trail = trail;
        self.trail_bindings = bindings;
        self.quiet_button(cx);
        cx.notify();
    }

    pub fn trail_target(&self, key: &str) -> Option<TrailTarget> {
        match self.trail_route(key) {
            TrailRoute::Bound(target) => Some(target),
            TrailRoute::Legacy | TrailRoute::Rejected => None,
        }
    }

    pub(crate) fn trail_route(&self, key: &str) -> TrailRoute {
        if self.picture.is_some() || key == QUIET {
            return TrailRoute::Rejected;
        }
        let mut current = self.trail.iter().filter(|entry| entry.key == key);
        let Some(entry) = current.next() else {
            return TrailRoute::Rejected;
        };
        if current.next().is_some() {
            return TrailRoute::Rejected;
        }
        let Some(bindings) = &self.trail_bindings else {
            return TrailRoute::Legacy;
        };
        match bindings.get(&entry.key) {
            Some(Some(binding)) if binding.plugin == entry.plugin && binding.page == entry.page => {
                TrailRoute::Bound(TrailTarget {
                    key: entry.key.clone(),
                    binding: binding.clone(),
                })
            }
            _ => TrailRoute::Rejected,
        }
    }
}

#[cfg(test)]
mod tests {
    use app_kit::{Amount, time_text::Clock};
    use gpui::TestAppContext;

    use super::{Island, QUIET, TrailRoute};
    use crate::{
        Deed, TrailId, TrailReply,
        tests::{bench, trail},
    };

    #[gpui::test]
    fn only_the_same_continuous_binding_survives_display_updates(cx: &mut TestAppContext) {
        let mut bench = bench(cx);
        bench.ask(|island, _, cx| {
            let id = TrailId::new();
            let mut entry = trail("clock", None);
            entry.plugin = "timer".into();
            island.set_bound_trail(vec![(entry.clone(), id.clone())], cx);
            let held = island.trail_target("clock").unwrap();
            assert_eq!(held.id(), &id);
            assert_eq!(held.key(), &entry.key);
            assert_eq!(held.plugin(), &entry.plugin);
            assert_eq!(held.page(), None);
            assert_eq!(island.host.try_trail(&held, cx), TrailReply::Rejected);

            entry.name = "now".into();
            entry.text = "updated".into();
            entry.time = Some(Clock::Held(500));
            entry.progress = Some(Amount::Value(0.5));
            entry.rank = 4;
            let first = (trail("other", None), TrailId::new());
            island.set_bound_trail(vec![first, (entry.clone(), id)], cx);
            assert_eq!(island.trail_target("clock").as_ref(), Some(&held));

            island.set_bound_trail(vec![(entry.clone(), TrailId::new())], cx);
            let next = island.trail_target("clock").unwrap();
            assert_ne!(held, next);
            island.set_bound_trail(Vec::new(), cx);
            assert_eq!(island.trail_route("clock"), TrailRoute::Rejected);
            assert!(island.bar_originals().is_empty());
            island.set_bound_trail(vec![(entry, TrailId::default())], cx);
            let back = island.trail_target("clock").unwrap();
            assert_ne!(back, held);
            assert_ne!(back, next);
        });
        assert!(!bench.deeds().iter().any(|deed| matches!(deed, Deed::TrailPressed { .. })));
    }

    #[gpui::test]
    fn the_key_owner_and_page_must_still_match(cx: &mut TestAppContext) {
        let mut bench = bench(cx);
        bench.ask(|island, window, cx| {
            let id = TrailId::new();
            let mut entry = trail("item", Some("a"));
            island.set_bound_trail(vec![(entry.clone(), id.clone())], cx);
            let held = island.trail_target("item").unwrap();
            assert_eq!(held.page(), entry.page.as_ref());
            island.trail[0].plugin = "other".into();
            assert_eq!(island.trail_route("item"), TrailRoute::Rejected);
            island.trail[0].plugin = entry.plugin.clone();
            island.trail[0].page = None;
            assert_eq!(island.trail_target("item"), None);

            entry.page = Some("b".into());
            island.set_bound_trail(vec![(entry.clone(), id)], cx);
            assert_ne!(island.trail_target("item").unwrap(), held);
            island.plugin_stopped("item", window, cx);
            assert_eq!(island.trail_route("item"), TrailRoute::Rejected);

            let mut other = entry.clone();
            other.plugin = "other".into();
            let duplicates = vec![(entry.clone(), TrailId::new()), (other, TrailId::new())];
            island.set_bound_trail(duplicates, cx);
            assert_eq!(island.trail_route("item"), TrailRoute::Rejected);
            island.plugin_stopped("item", window, cx);
            assert_eq!(island.trail_route("item"), TrailRoute::Rejected);
            island.set_bound_trail(vec![(entry.clone(), TrailId::new())], cx);
            assert!(island.trail_target("item").is_some());
            island.set_trail(vec![entry], cx);
            assert_eq!(island.trail_route("item"), TrailRoute::Legacy);
            assert_eq!(island.trail_target("item"), None);
        });
    }

    #[gpui::test]
    fn quiet_buttons_and_pictures_never_bind_to_plugin_actions(cx: &mut TestAppContext) {
        let mut bench = bench(cx);
        bench.ask(|island, window, cx| {
            island.configure_notices(Default::default(), Default::default(), window, cx);
            let quiet = (trail(QUIET, None), TrailId::new());
            let item = (trail("clock", None), TrailId::new());
            island.set_bound_trail(vec![quiet, item], cx);
            assert_eq!(island.bar_originals().len(), 2);
            assert_eq!(island.trail_route(QUIET), TrailRoute::Rejected);
            assert!(island.trail_target("clock").is_some());
        });
        bench.cx.update(|_, cx| {
            let picture = Island::picture_of(&bench.island, cx);
            picture.update(cx, |island, cx| {
                assert_eq!(island.trail_route("clock"), TrailRoute::Rejected);
                island.set_bound_trail(vec![(trail("clock", None), TrailId::new())], cx);
                assert_eq!(island.trail_target("clock"), None);
            });
        });
    }
}

use app_kit::{
    Lang, Size,
    button::{Button, ButtonStyle},
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Styled, Window, div};

use super::{FreshSettings, keys, pages};
use crate::{Facts, Word};

const MOST: usize = 50;

type Stop = (SharedString, Option<&'static str>);

#[derive(Default)]
pub(super) struct Trail {
    past: Vec<Stop>,
    ahead: Vec<Stop>,
    is_walking: bool,
    held: Option<(SharedString, Pixels)>,
}

impl Trail {
    pub(super) fn left(&mut self, page: Stop) {
        if self.is_walking {
            return;
        }
        self.ahead.clear();
        self.past.push(page);
        if self.past.len() > MOST {
            self.past.remove(0);
        }
    }

    pub(super) fn hold(&mut self, from: &SharedString, to: &str, offset: Pixels, goes_in: bool) -> Option<Pixels> {
        if goes_in {
            self.held = Some((from.clone(), offset));
            return None;
        }
        self.held.take().filter(|(page, _)| page == to).map(|(_, offset)| offset)
    }

    pub(super) fn remember_scroll(&mut self, from: SharedString, offset: Pixels) {
        self.held = Some((from, offset));
    }

    fn next(&mut self, back: bool, stands: impl Fn(&str) -> bool) -> Option<Stop> {
        let pages = if back { &mut self.past } else { &mut self.ahead };
        while let Some(page) = pages.pop() {
            if stands(&page.0) {
                return Some(page);
            }
        }
        None
    }

    fn has(&self, back: bool, stands: impl Fn(&str) -> bool) -> bool {
        let pages = if back { &self.past } else { &self.ahead };
        pages.iter().any(|(page, _)| stands(page))
    }

    fn came(&mut self, back: bool, from: Stop) {
        if back { &mut self.ahead } else { &mut self.past }.push(from);
    }
}

fn stands(page: &str, at: &str, facts: &Facts) -> bool {
    page != at && pages::plugin_of(page).is_none_or(|plugin| facts.has_plugin(plugin))
}

impl FreshSettings {
    pub(super) fn steps(&self, lang: Lang, cx: &Context<Self>) -> Option<AnyElement> {
        let can = [
            self.trail.has(true, |page| stands(page, &self.at, &self.known.facts))
                || self.parent().is_some_and(|_| pages::has_above(&self.at)),
            self.trail.has(false, |page| stands(page, &self.at, &self.known.facts)),
        ];
        let button = |back: bool, can: bool| {
            let (id, icon, word, keys) = if back { ("back", "chevron-left", Word::StepBack, keys::BACK) } else { ("ahead", "chevron-right", Word::StepAhead, keys::AHEAD) };
            let this = cx.weak_entity();
            Button::icon_only(id, icon, format!("{} {}", word.text(lang), keys::drawn(keys))).style(ButtonStyle::Ghost).size(Size::S).disabled(!can)
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.step(back, window, cx));
                })
        };
        can.contains(&true).then(|| {
            div().id("steps").flex_none().occlude().flex().items_center().children([button(true, can[0]), button(false, can[1])]).into_any_element()
        })
    }

    pub(super) fn step(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (at, facts) = ((self.at.clone(), self.origin), &self.known.facts);
        let to = self.trail.next(back, |page| stands(page, &at.0, facts));
        let Some((to, origin)) = to.or_else(|| Some((self.parent().filter(|_| back && pages::has_above(&self.at))?.into(), None))) else { return };
        self.walk(to, window, cx);
        self.origin = origin;
        if let Some(origin) = origin {
            self.panels.point(&self.at, &origin.into(), cx);
        }
        self.trail.came(back, at);
        cx.stop_propagation();
    }

    fn walk(&mut self, to: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.trail.is_walking = true;
        self.enter(to, window, cx);
        self.trail.is_walking = false;
    }

    pub(super) fn leave_gone_plugin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let facts = &self.known.facts;
        let is_gone = facts.trouble.is_running && pages::plugin_of(&self.at).is_some_and(|plugin| !facts.has_plugin(plugin));
        if is_gone && let Some(above) = self.parent() {
            self.walk(above.into(), window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_back_and_forward_and_a_new_page_ends_the_way_ahead() {
        let mut trail = Trail::default();
        for page in ["home", "look", "gone"] {
            trail.left((page.into(), None));
        }
        let stands = |page: &str| page != "gone";
        assert_eq!(trail.next(true, stands).unwrap().0, "look");
        trail.came(true, ("network".into(), None));
        assert_eq!(trail.next(false, stands).unwrap().0, "network");
        trail.came(false, ("look".into(), None));
        assert_eq!(trail.next(true, stands).unwrap().0, "look");
        trail.came(true, ("network".into(), None));
        trail.left(("look".into(), None));
        assert_eq!(trail.next(false, stands), None);
        for page in 0..80 {
            trail.left((page.to_string().into(), None));
        }
        assert_eq!(trail.past.len(), MOST);
    }
}

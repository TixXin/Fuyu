use app_kit::{
    Lang, Size,
    button::{Button, ButtonStyle},
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{FreshSettings, keys, pages};
use crate::{Facts, Word};

const MOST: usize = 50;

#[derive(Default)]
pub(super) struct Trail {
    past: Vec<SharedString>,
    ahead: Vec<SharedString>,
    is_walking: bool,
}

impl Trail {
    pub(super) fn left(&mut self, page: SharedString) {
        if self.is_walking {
            return;
        }
        self.ahead.clear();
        self.past.push(page);
        if self.past.len() > MOST {
            self.past.remove(0);
        }
    }

    fn next(&mut self, back: bool, stands: impl Fn(&str) -> bool) -> Option<SharedString> {
        let pages = if back { &mut self.past } else { &mut self.ahead };
        while let Some(page) = pages.pop() {
            if stands(&page) {
                return Some(page);
            }
        }
        None
    }

    fn has(&self, back: bool, stands: impl Fn(&str) -> bool) -> bool {
        let pages = if back { &self.past } else { &self.ahead };
        pages.iter().any(|page| stands(page))
    }

    fn came(&mut self, back: bool, from: SharedString) {
        if back { &mut self.ahead } else { &mut self.past }.push(from);
    }
}

fn stands(page: &str, at: &str, facts: &Facts) -> bool {
    page != at && pages::plugin_of(page).is_none_or(|plugin| facts.has_plugin(plugin))
}

impl FreshSettings {
    pub(super) fn steps(&self, lang: Lang, cx: &Context<Self>) -> Option<AnyElement> {
        let can = [true, false].map(|back| self.trail.has(back, |page| stands(page, &self.at, &self.known.facts)));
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
        let (at, facts) = (self.at.clone(), &self.known.facts);
        let to = self.trail.next(back, |page| stands(page, &at, facts));
        let Some(to) = to else {
            if back {
                self.up(window, cx);
            }
            return;
        };
        self.trail.is_walking = true;
        self.enter(to, window, cx);
        self.trail.is_walking = false;
        self.trail.came(back, at);
        cx.stop_propagation();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_back_and_forward_and_a_new_page_ends_the_way_ahead() {
        let mut trail = Trail::default();
        for page in ["home", "look", "gone"] {
            trail.left(page.into());
        }
        let stands = |page: &str| page != "gone";
        assert_eq!(trail.next(true, stands).as_deref(), Some("look"));
        trail.came(true, "network".into());
        assert_eq!(trail.next(false, stands).as_deref(), Some("network"));
        trail.came(false, "look".into());
        assert_eq!(trail.next(true, stands).as_deref(), Some("look"));
        trail.came(true, "network".into());
        trail.left("look".into());
        assert_eq!(trail.next(false, stands), None);
        for page in 0..80 {
            trail.left(page.to_string().into());
        }
        assert_eq!(trail.past.len(), MOST);
    }
}

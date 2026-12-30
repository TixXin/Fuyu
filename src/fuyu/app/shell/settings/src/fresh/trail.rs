use app_kit::{
    Lang, Size,
    button::{Button, ButtonStyle},
    input::{EditorFocus, editor_focus},
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Styled, Window, div};

use super::{FreshSettings, keys, pages, plugins::Filter};
use crate::{Facts, Word, pages::MARKET};

const MOST: usize = 50;

type Stop = (SharedString, Option<&'static str>);
type Visit = (SharedString, Option<&'static str>, Option<Position>);

#[derive(Debug, PartialEq)]
enum Position {
    Plugins(Filter, SharedString, (usize, f32)),
    Market((usize, f32)),
}

#[derive(Default)]
pub(super) struct Trail {
    past: Vec<Visit>,
    ahead: Vec<Visit>,
    position: Option<Position>,
    is_walking: bool,
    held: Option<(SharedString, Pixels)>,
}

impl Trail {
    pub(super) fn left(&mut self, page: Stop) {
        if self.is_walking {
            return;
        }
        self.ahead.clear();
        self.past.push((page.0, page.1, self.position.take()));
        if self.past.len() > MOST {
            self.past.remove(0);
        }
    }

    pub(super) fn hold(&mut self, from: &SharedString, to: &str, offset: Pixels, goes_in: bool) -> Option<Pixels> {
        let keep = match from.as_ref() {
            pages::PLUGIN_LIST => to == MARKET,
            MARKET => to == pages::PLUGIN_LIST || pages::plugin_of(to).is_some(),
            _ => false,
        };
        if !keep {
            self.position = None;
        }
        if goes_in {
            self.held = Some((from.clone(), offset));
            return None;
        }
        self.held.take().filter(|(page, _)| page == to).map(|(_, offset)| offset)
    }

    pub(super) fn remember_scroll(&mut self, from: SharedString, offset: Pixels) {
        self.held = Some((from, offset));
    }

    fn next(&mut self, back: bool, stands: impl Fn(&str) -> bool) -> Option<Visit> {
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
        pages.iter().any(|(page, _, _)| stands(page))
    }

    fn came(&mut self, back: bool, from: Stop) {
        let visit = (from.0, from.1, self.position.take());
        if back { &mut self.ahead } else { &mut self.past }.push(visit);
    }
}

fn stands(page: &str, at: &str, facts: &Facts) -> bool {
    page != at && pages::plugin_of(page).is_none_or(|plugin| facts.has_plugin(plugin))
}

impl FreshSettings {
    pub(super) fn steps(&mut self, lang: Lang, cx: &Context<Self>) -> Option<AnyElement> {
        self.trail.position = match self.at.as_ref() {
            pages::PLUGIN_LIST => {
                let (filter, query, line) = self.shelf.trail_position();
                Some(Position::Plugins(filter, query, line))
            }
            MARKET => Some(Position::Market(self.market.line())),
            _ => None,
        };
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
        let Some((to, origin, position)) = to.or_else(|| {
            let parent = self.parent().filter(|_| back && pages::has_above(&self.at))?;
            Some((parent.into(), None, None))
        }) else { return };
        let focus = back && at.0 == MARKET && to == pages::PLUGIN_LIST
            && window.last_input_was_keyboard() && (self.hidden || window.is_window_active())
            && !self.sides.read(cx).is_drawer_open() && !window.has_active_prompt()
            && matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control)
            && !self.panels.is_in_list(window, cx);
        self.walk(to, window, cx);
        self.origin = origin;
        if let Some(origin) = origin {
            self.panels.point(&self.at, &origin.into(), cx);
        }
        self.trail.came(back, at);
        match position {
            Some(Position::Plugins(filter, query, line)) => {
                self.shelf.resume(filter, query.to_string(), window, cx);
                self.shelf.restore_line(line);
            }
            Some(Position::Market(line)) => self.market.restore_line(line),
            None => {}
        }
        if focus {
            self.focus_plugin_list(window, cx);
        }
        cx.stop_propagation();
    }

    fn walk(&mut self, to: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.trail.is_walking = true;
        if (self.at == MARKET || to == MARKET)
            && (self.panels.search.read(cx).is_focused(window, cx) || self.panels.is_in_list(window, cx))
        {
            self.shelf.close_peek();
            self.market.close_peek();
            self.go(to, window, cx);
        } else {
            self.enter(to, window, cx);
        }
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

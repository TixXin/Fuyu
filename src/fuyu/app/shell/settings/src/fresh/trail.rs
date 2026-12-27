use gpui::{Context, SharedString, Window};

use super::{FreshSettings, pages};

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

    fn came(&mut self, back: bool, from: SharedString) {
        if back { &mut self.ahead } else { &mut self.past }.push(from);
    }
}

impl FreshSettings {
    pub(super) fn step(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (at, facts) = (self.at.clone(), &self.known.facts);
        let to = self.trail.next(back, |page| at.as_ref() != page && pages::plugin_of(page).is_none_or(|plugin| facts.has_plugin(plugin)));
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

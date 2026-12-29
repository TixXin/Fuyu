use gpui::{Context, ScrollHandle, SharedString, Window, point, px};

use super::{FreshSettings, pages};

impl FreshSettings {
    pub(super) fn parent(&self) -> Option<&'static str> {
        self.origin.or_else(|| pages::above(&self.at))
    }

    pub fn go(&mut self, to: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.later = None;
        let (from, origin) = (self.parent(), self.origin);
        let before = from.map_or_else(|| self.at.clone(), SharedString::from);
        let parent = if self.at == to { from } else { pages::above(&to) };
        let after = parent.map_or_else(|| to.clone(), SharedString::from);
        let stays = pages::is_tab(&self.at) && pages::is_tab(&to);
        if self.at != to {
            self.options = false;
            self.close_review(cx);
            if self.at == pages::HOME {
                self.leave_home(window, cx);
            }
            let depth = |page: &str, top: &str| f32::from(u8::from(!pages::is_tab(page) && page != top));
            let deeper = depth(&to, &after) - depth(&self.at, &before);
            self.send_typed(window, cx);
            self.stage.opacity = None;
            self.stage.dimmed = false;
            self.stage.compare = false;
            if !pages::is_look(&to) {
                self.stage.backdrop = 0;
            }
            self.appearance.leave();
            self.worn.leave(&mut self.known.theme);
            self.show_tried(None, cx);
            self.end_act(window, cx);

            self.leave_topic(stays);
            self.stage.drop_pull(cx);
            self.pending_scroll = None;
            self.wanted = None;
            self.pointed_card = None;
            self.origin = parent.filter(|&page| self.at == page);
            self.turned(&to, cx);
            let goes_in = pages::above(&to) == Some(self.at.as_ref());
            let offset = self.trail.hold(&self.at, &to, self.scroll.offset().y, goes_in);
            let is_deep = [&self.at, &to].into_iter().any(|page| pages::is_deep(page));
            let left = std::mem::replace(&mut self.at, to);
            self.enter_shortcuts(&self.at.clone(), &left, window, cx);
            if !stays || is_deep {
                self.trail.left((left, origin));
            }
            if !stays {
                self.worn.clear();
                self.left_page();
            }
            self.restoration_page(cx);
            self.look_at_apps(window, cx);
            self.problem = None;
            if !stays {
                self.arrive.start(deeper, cx);
            }
            self.stage.stays = stays;
            self.scroll = ScrollHandle::new();
            if let Some(offset) = offset {
                self.scroll.set_offset(point(px(0.0), offset));
            }
            self.open_places(window, cx);
            if self.at == crate::pages::MARKET {
                self.reset_market_scroll();
            }
            if self.at == pages::HOME {
                self.sync_home(window, cx);
            }
            self.fill(window, cx);
            self.fill_trail(cx);
            self.watch_topic(window, cx);
            if self.loaded && (pages::is_notices(&self.at) || pages::is_look(&self.at)) {
                self.reload(cx);
            }
            self.tour(window, cx);
            cx.notify();
        }
        if before != after {
            self.shelf.reset(window, cx);
        }
        self.panels.point(&self.at, &after, cx);
    }

    pub(crate) fn enter(&mut self, to: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.shelf.close_peek();
        self.market.close_peek();
        if pages::plugin_of(&self.at).is_some() && self.parent() == Some(crate::pages::LAYOUT) && to == crate::pages::LAYOUT {
            self.focus_places(window, cx);
        } else if let Some(plugin) = pages::plugin_of(&self.at).filter(|_| self.parent() == Some(to.as_ref())) {
            self.shelf.return_to(plugin, window, cx);
        } else {
            window.blur(cx);
        }
        self.go(to, window, cx);
    }
}

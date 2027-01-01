use app_shell_core::arbiter::{
    banner::{Banner, Closed},
    desk::Reply,
    form::is_ordinary,
    notices::Mode,
};
use app_kit::Theme;
use gpui::{Context, Window};

use super::Island;
use crate::{host::Notice, words::merged_title};

const MOST: usize = 50;
const NAMED: usize = 4;

struct Bundle {
    first: Notice,
    others: Vec<Notice>,
}

#[derive(Default)]
pub(super) struct Merging {
    bundles: Vec<Bundle>,
}

fn is_plain(banner: &Banner) -> bool {
    is_ordinary(banner) && !banner.has_view && !(banner.title.is_empty() && banner.body.is_empty())
}

fn headline(notice: &Notice) -> &str {
    let banner = &notice.banner;
    if banner.title.is_empty() { &banner.body } else { &banner.title }
}

impl Bundle {
    fn holds(&self, banner: &Banner) -> bool {
        self.first.banner.is(&banner.plugin, &banner.id)
    }

    fn said(&self, lang: app_kit::Lang) -> Notice {
        let mut said = self.first.clone();
        if self.others.is_empty() {
            return said;
        }
        let mut names: Vec<&str> = Vec::new();
        for one in self.others.iter().rev().chain([&self.first]).map(headline) {
            if !names.contains(&one) && names.len() < NAMED {
                names.push(one);
            }
        }
        said.banner.title = merged_title(self.others.len() + 1, lang);
        said.banner.body = names.join(" · ");
        said.banner.buttons.clear();
        said.on.clear();
        said.page = self.others.last().and_then(|one| one.page.clone()).or(said.page);
        said
    }
}

impl Merging {
    pub(super) fn stopped(&mut self, plugin: &str) {
        self.bundles.retain(|bundle| bundle.first.banner.plugin != plugin);
    }

    fn place(&self, plugin: &str, id: &str) -> Option<(usize, usize)> {
        self.bundles.iter().enumerate().find_map(|(at, bundle)| {
            Some((at, bundle.others.iter().position(|one| one.banner.is(plugin, id))?))
        })
    }
}

impl Island {
    pub(super) fn merge_or_deliver(
        &mut self,
        notice: Notice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let banner = &notice.banner;
        if let Some((at, index)) = self.merging.place(&banner.plugin, &banner.id) {
            if is_plain(banner) {
                self.merging.bundles[at].others[index] = notice;
                return self.say_bundle(at, window, cx);
            }
            self.merging.bundles[at].others.remove(index);
            self.say_bundle(at, window, cx);
            return self.hold_or_deliver(notice, window, cx);
        }
        if let Some(at) = self.merging.bundles.iter().position(|bundle| bundle.holds(banner)) {
            if is_plain(banner) {
                self.merging.bundles[at].first = notice;
                return self.say_bundle(at, window, cx);
            }
            let gone = self.merging.bundles.remove(at);
            self.tell_others(gone, Closed::Withdrawn, cx);
            return self.hold_or_deliver(notice, window, cx);
        }
        if !self.reminders.settings.merges || self.picture.is_some() || !is_plain(banner) || self.is_open()
            || self.mode_of(banner) == Mode::Drop
            || self.desk.is_quiet() || !self.desk.switches(&banner.plugin).interrupts
            || self.desk.wishes_off(&banner.plugin, &banner.id)
            || self.desk.banners().position(&banner.plugin, &banner.id).is_some()
            || self.waiting.held(&banner.plugin, &banner.id).is_some()
        {
            return self.hold_or_deliver(notice, window, cx);
        }
        let target = self.waiting.of_plugin(&banner.plugin)
            .chain(self.notices.iter().filter(|one| one.banner.plugin == banner.plugin))
            .find(|one| is_plain(&one.banner) && self.mode_of(&one.banner) == self.mode_of(banner))
            .cloned();
        let Some(first) = target else {
            return self.hold_or_deliver(notice, window, cx);
        };
        let at = match self.merging.bundles.iter().position(|bundle| bundle.holds(&first.banner)) {
            Some(at) => at,
            None => {
                self.merging.bundles.push(Bundle { first, others: Vec::new() });
                self.merging.bundles.len() - 1
            }
        };
        let others = &mut self.merging.bundles[at].others;
        if others.len() >= MOST {
            others.remove(0);
        }
        others.push(notice);
        self.say_bundle(at, window, cx)
    }

    fn say_bundle(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> Reply {
        let said = self.merging.bundles[at].said(Theme::of(cx).lang);
        self.hold_or_deliver(said, window, cx)
    }

    fn hold_or_deliver(&mut self, notice: Notice, window: &mut Window, cx: &mut Context<Self>) -> Reply {
        match self.hold_back(&notice, window, cx) {
            Some(reply) => reply,
            None => self.deliver(notice, window, cx),
        }
    }

    pub(super) fn take_merged(&mut self, plugin: &str, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some((at, index)) = self.merging.place(plugin, id) {
            self.merging.bundles[at].others.remove(index);
            self.tell_gone(plugin, id, Closed::Withdrawn, cx);
            self.say_bundle(at, window, cx);
            return true;
        }
        false
    }

    pub(super) fn end_bundle(&mut self, plugin: &str, id: &str, why: Closed, cx: &mut Context<Self>) {
        if let Some(at) = self.merging.bundles.iter().position(|bundle| bundle.first.banner.is(plugin, id)) {
            let gone = self.merging.bundles.remove(at);
            self.tell_others(gone, why, cx);
        }
    }

    fn tell_others(&mut self, bundle: Bundle, why: Closed, cx: &mut Context<Self>) {
        for one in bundle.others {
            if why == Closed::Withdrawn && self.reminders.settings.missed {
                self.keep_missed(&one);
            }
            self.tell_gone(&one.banner.plugin, &one.banner.id, why, cx);
        }
    }
}

use app_shell_core::{
    arbiter::{
        attention::Cause,
        banner::{Banner, Closed, Told},
        desk::Reply,
    },
    open::session::OpenedBy,
};
use gpui::{Context, SharedString, Window};

use super::{Island, now};
use crate::host::{Deed, Notice};

const KEPT_BANNERS: usize = 256;

#[derive(Clone, Debug)]
pub(super) struct BannerNote {
    pub on: String,
    pub page: Option<SharedString>,
    pub timer: bool,
    waits: bool,
}

impl BannerNote {
    fn of(notice: &Notice) -> Self {
        Self {
            on: notice.on.clone(),
            page: notice.page.clone(),
            timer: notice.banner.cause == Cause::Timer,
            waits: waits_for_answer(&notice.banner),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum BannerOpen {
    Act(String),
    Page(SharedString),
    Host,
}

pub(super) fn waits_for_answer(banner: &Banner) -> bool {
    banner.is_request()
        || banner.cause == Cause::NeedsAnswer
        || banner.buttons.iter().any(|button| !button.travels())
}

impl Island {
    pub(crate) fn matches_banner(&self, plugin: &str, id: &str, revision: u64, serial: u64) -> bool {
        if self.picture.is_some() {
            return false;
        }
        if revision == 0 && self.said_is(plugin, id) {
            return true;
        }
        self.shown.scroll.serial == serial && self.measured_card().is_some_and(|banner| {
            banner.is(plugin, id) && banner.revision == revision
        })
    }

    pub fn notify_user(
        &mut self,
        notice: Notice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        self.light_edge(&notice, cx);
        if let Some(reply) = self.say_at_pointer(&notice, cx) {
            return reply;
        }
        if let Some(reply) = self.keep_for_later(&notice, window, cx) {
            return reply;
        }
        self.merge_or_deliver(notice, window, cx)
    }

    pub(super) fn deliver(
        &mut self,
        notice: Notice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let display = crate::banner::for_display(notice);
        let cleaned = crate::banner::actions(&display);
        let banner = cleaned.banner.clone();
        if self.desk.banners().position(&banner.plugin, &banner.id).is_none()
            && self.reminders.duplicate(&cleaned, now(cx))
        {
            return Reply::Nowhere;
        }
        let note = BannerNote::of(&cleaned);
        let place = self
            .notices
            .iter()
            .position(|notice| notice.banner.is(&banner.plugin, &banner.id));
        let (reply, told) = self.desk.banner(banner.clone(), now(cx));
        if matches!(reply, Reply::Shown | Reply::Queued { .. }) {
            if !self.is_hidden() && self.desk.may_light(&banner.plugin)
                && (matches!(reply, Reply::Queued { .. }) || place.is_some())
                && place.is_none_or(|index| crate::banner::actions(&self.notices[index]) != cleaned)
            {
                self.lights.offer(&cleaned, &self.reminders.settings, now(cx));
            }
            match place {
                Some(at) => {
                    let previous = &self.notices[at];
                    if self.shown.is_card(&banner)
                        && ((banner.revision == 0 && previous.banner != display.banner)
                            || previous.on != display.on
                            || previous.banner.buttons.iter().map(|b| &b.label)
                                .ne(display.banner.buttons.iter().map(|b| &b.label)))
                    {
                        self.reset_card(cx);
                    }
                    self.notices[at] = display;
                }
                None => self.notices.push(display),
            }
            let key = (banner.plugin.clone(), banner.id.clone());
            self.banner_notes.retain(|(known, _)| *known != key);
            if self.banner_notes.len() >= KEPT_BANNERS {
                self.banner_notes.pop_front();
            }
            self.banner_notes.push_back((key, note));
        }
        self.hear(told, cx);
        self.changed(window, cx);
        reply
    }

    pub fn withdraw(
        &mut self,
        plugin: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.take_pointed(plugin, id, cx) || self.take_merged(plugin, id, window, cx) {
            return;
        }
        self.take_waiting(plugin, id, cx);
        let told = self.desk.withdraw(plugin, id, now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub(crate) fn dismiss(
        &mut self,
        plugin: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.said_is(plugin, id) {
            return self.unsay(window, cx);
        }
        if let Some(banner) = self.desk.banners().banner(plugin, id)
            && let Some(card) = self.request_card(banner)
        {
            if !self.in_answer_window(window) || !self.measured_card().is_some_and(|shown| card.matches(shown)) {
                return;
            }
            if self.sent.queued(banner) {
                return self.acknowledge(&card, window, cx);
            }
        }
        let told = self.desk.dismiss(plugin, id, now(cx));
        self.hear(told, cx);
        self.check_demotion(plugin, cx);
        self.changed(window, cx);
    }

    pub(crate) fn answer(
        &mut self,
        plugin: &str,
        id: &str,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.desk.banners().banner(plugin, id).is_some_and(|banner| {
            self.request_card(banner).is_none() && banner.buttons.iter().any(|button| button.action == action)
        }) {
            self.press_unchecked(plugin, id, action, window, cx);
        }
    }

    fn note_of(&self, plugin: &str, id: &str) -> Option<BannerNote> {
        if let Some(notice) = self.notices.iter().find(|one| one.banner.is(plugin, id)) {
            return Some(BannerNote::of(notice));
        }
        self.banner_notes
            .iter()
            .find(|((owner, key), _)| owner == plugin && key == id)
            .map(|(_, note)| note.clone())
    }

    fn what_opens(&self, plugin: &str, note: Option<&BannerNote>) -> Option<BannerOpen> {
        if let Some(on) = note.map(|note| &note.on).filter(|on| !on.is_empty()) {
            return Some(BannerOpen::Act(on.clone()));
        }
        if note.is_some_and(|note| note.page.as_deref() == Some(super::brief::NOW_PAGE)) {
            return Some(BannerOpen::Host);
        }
        let page = note
            .and_then(|note| note.page.clone())
            .filter(|key| self.entry(key).is_some())
            .or_else(|| self.page_of(plugin));
        if let Some(page) = page {
            return Some(BannerOpen::Page(page));
        }
        note.is_some_and(|note| note.timer)
            .then_some(BannerOpen::Host)
    }

    pub(super) fn can_open_notice(&self, notice: &Notice) -> bool {
        let banner = &notice.banner;
        self.picture.is_none()
            && self.desk.banners().shown().is_some_and(|shown| {
                shown.is(&banner.plugin, &banner.id) && shown.revision == banner.revision
            })
            && self.what_opens(&banner.plugin, Some(&BannerNote::of(notice))).is_some()
    }

    fn open_for_banner(
        &mut self,
        plugin: &str,
        id: &str,
        from_toast: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let note = self.note_of(plugin, id);
        let mut open = self.what_opens(plugin, note.as_ref());
        if note.as_ref().is_some_and(|note| note.waits) {
            let Some(banner) = self.desk.banners().banner(plugin, id) else {
                return false;
            };
            if let Some(BannerOpen::Act(action)) = &open {
                if self.host.inspect_banner(banner, action, cx) {
                    return true;
                }
                if banner.revision != 0 {
                    let Some(page) = self.page_of(plugin) else { return false };
                    open = Some(BannerOpen::Page(page));
                }
            }
        }
        match open {
            Some(BannerOpen::Act(action)) => {
                let deed = Deed::BannerPressed {
                    plugin: plugin.to_owned(),
                    id: id.to_owned(),
                    action,
                };
                self.tell(deed, cx);
                true
            }
            Some(BannerOpen::Page(page)) if !from_toast => {
                self.open_at(Some(&page), OpenedBy::Click, window, cx);
                true
            }
            None if !from_toast => false,
            _ => {
                let deed = Deed::ToastOpened {
                    plugin: plugin.to_owned(),
                    id: id.to_owned(),
                };
                self.tell(deed, cx);
                true
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn banner_serial(&self) -> u64 {
        self.shown.scroll.serial
    }

    pub(crate) fn accessible_open_banner(
        island: gpui::WeakEntity<Self>,
        plugin: String,
        id: String,
        revision: u64,
        serial: u64,
    ) -> impl Fn(Option<&gpui::accesskit::ActionData>, &mut Window, &mut gpui::App) {
        move |_, window, cx| {
            drop(island.update(cx, |island, cx| {
                island.open_banner_from_reader(&plugin, &id, revision, serial, window, cx);
            }));
        }
    }

    pub(crate) fn open_banner_from_reader(
        &mut self,
        plugin: &str,
        id: &str,
        revision: u64,
        serial: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_hidden()
            && !self.popups.is_open()
            && !self.resize.menu
            && self.matches_banner(plugin, id, revision, serial)
        {
            self.open_banner(plugin, id, window, cx);
        }
    }

    pub fn open_banner(
        &mut self,
        plugin: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(banner) = self.desk.banners().shown().filter(|banner| banner.is(plugin, id)) else {
            return;
        };
        if self.is_brief(banner) && self.picture.is_none() {
            let told = self.desk.act(plugin, id, now(cx));
            self.hear(told, cx);
            return self.open_now(window, cx);
        }
        let waits = waits_for_answer(banner);
        if self.picture.is_some() || (waits && self.measured_card().is_none()) {
            return;
        }
        if !self.open_for_banner(plugin, id, false, window, cx) {
            return;
        }
        if !waits {
            let told = self.desk.act(plugin, id, now(cx));
            self.hear(told, cx);
        }
        self.changed(window, cx);
    }

    pub fn toast_pressed(
        &mut self,
        plugin: &str,
        id: &str,
        action: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picture.is_some() {
            return;
        }
        let queued = self.desk.banners().banner(plugin, id).cloned();
        if let Some(action) = action {
            let Some(banner) = queued.filter(Banner::travels) else {
                return;
            };
            let mut buttons = banner.buttons.iter();
            if buttons.any(|button| button.action == action && button.travels()) {
                self.answer(plugin, id, action, window, cx);
            }
            return;
        }
        if queued.as_ref().is_some_and(|banner| !banner.travels()) {
            return;
        }
        self.open_for_banner(plugin, id, true, window, cx);
        let Some(banner) = queued else {
            return;
        };
        if waits_for_answer(&banner) {
            return self.bring_up(plugin, id, window, cx);
        }
        let told = self.desk.act(plugin, id, now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub fn bring_up(
        &mut self,
        plugin: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let told = self.desk.asked_for(plugin, id, now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub fn more_pressed(&mut self) {
        self.desk.more_used_up();
    }

    pub fn toast_shown(&mut self, plugin: &str, id: &str) {
        self.desk.toast_shown(plugin, id);
    }

    pub fn toast_never_shown(
        &mut self,
        plugin: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.desk.toast_never_shown(plugin, id);
        self.changed(window, cx);
    }

    pub fn toast_refused(&mut self, plugin: &str, id: &str) {
        self.desk.toast_refused(plugin, id);
    }

    pub(super) fn hear(&mut self, told: Vec<Told>, cx: &mut Context<Self>) {
        for one in told {
            match one {
                Told::Shown(banner) => {
                    if self.draws_a_card() || self.is_open() {
                        self.leaving = None;
                    }
                    self.listing = false;
                    self.card_changed();
                    self.tell(Deed::BannerShown {
                        plugin: banner.plugin,
                        id: banner.id,
                    }, cx);
                }
                Told::Closed(banner, why) => self.close_banner(banner, why, cx),
            }
        }
        self.sent.reconcile(&self.desk);
    }

    fn close_banner(&mut self, banner: Banner, why: Closed, cx: &mut Context<Self>) {
        let card = self.request_card(&banner);
        let legacy = self.sent.finish(&banner);
        let at = self.notices.iter().position(|notice| notice.banner.is(&banner.plugin, &banner.id));
        let replaced = card.as_ref().is_some_and(|card| {
            at.is_some_and(|at| !card.matches(&self.notices[at].banner))
                || self.desk.banners().banner(card.plugin(), card.id()).is_some()
        });
        if !replaced {
            self.end_bundle(&banner.plugin, &banner.id, why, cx);
            self.lights.close(&banner, why);
            let mut gone = at.map(|at| self.notices.remove(at));
            if let Some(notice) = &gone {
                self.reminders.closed(&crate::banner::actions(notice), now(cx));
                self.note_missed(notice, why);
            }
            if self.shown.is_card(&banner) && self.face != super::Face::Bar {
                if card.is_some() && let Some(notice) = &mut gone {
                    notice.banner.has_view = false;
                }
                self.leaving = gone;
            }
        }
        if let Some(card) = card.filter(|_| !legacy) {
            self.host.request_closed(&card, why, cx);
        } else if !replaced {
            self.tell(Deed::BannerClosed { plugin: banner.plugin, id: banner.id, why }, cx);
        }
    }
}

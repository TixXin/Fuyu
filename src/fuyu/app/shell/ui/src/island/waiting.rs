use app_shell_core::arbiter::{
    banner::{Banner, Closed},
    desk::Reply,
    form::{LOOK_AGAIN_MS, can_wait, keeps_waiting},
};
use gpui::{Context, Window};

use super::{Island, now};
use crate::host::{Deed, Notice};

const MOST: usize = 20;

struct Held {
    notice: Notice,
    since: f64,
}

#[derive(Default)]
pub(super) struct Waiting {
    held: Vec<Held>,
    looked: f64,
}

impl Waiting {
    pub(super) fn due_at(&self) -> Option<f64> {
        (!self.held.is_empty()).then_some(self.looked + LOOK_AGAIN_MS)
    }

    pub(super) fn stopped(&mut self, plugin: &str) {
        self.held.retain(|held| held.notice.banner.plugin != plugin);
    }

    pub(super) fn held(&self, plugin: &str, id: &str) -> Option<&Notice> {
        self.position(plugin, id).map(|at| &self.held[at].notice)
    }

    pub(super) fn of_plugin<'a>(&'a self, plugin: &'a str) -> impl Iterator<Item = &'a Notice> {
        self.held.iter().map(|held| &held.notice).filter(move |notice| notice.banner.plugin == plugin)
    }

    pub(super) fn replace_notice(&mut self, plugin: &str, old_id: &str, next: Notice) -> Option<usize> {
        let at = self.position(plugin, old_id)?;
        self.held[at].notice = next;
        Some(at)
    }

    pub(super) fn remove_notice(&mut self, plugin: &str, id: &str) -> Option<Notice> {
        let at = self.position(plugin, id)?;
        Some(self.held.remove(at).notice)
    }

    pub(super) fn drain_forbidden(&mut self, mut forbids: impl FnMut(&Banner) -> bool) -> Vec<Notice> {
        let held = std::mem::take(&mut self.held);
        let (dropped, kept): (Vec<_>, Vec<_>) = held.into_iter().partition(|item| forbids(&item.notice.banner));
        self.held = kept;
        dropped.into_iter().map(|item| item.notice).collect()
    }

    fn position(&self, plugin: &str, id: &str) -> Option<usize> {
        self.held.iter().position(|held| held.notice.banner.is(plugin, id))
    }
}

impl Island {
    pub(super) fn hold_back(&mut self, notice: &Notice, window: &mut Window, cx: &mut Context<Self>) -> Option<Reply> {
        let banner = &notice.banner;
        if let Some(at) = self.waiting.position(&banner.plugin, &banner.id) {
            if can_wait(&self.reminders.settings, banner) {
                self.waiting.held[at].notice = notice.clone();
                return Some(Reply::Queued { ahead: at });
            }
            self.waiting.held.remove(at);
            return None;
        }
        if !can_wait(&self.reminders.settings, banner)
            || self.picture.is_some()
            || self.is_hidden()
            || self.desk.is_quiet()
            || self.waiting.held.len() >= MOST
            || self.desk.banners().position(&banner.plugin, &banner.id).is_some()
            || self.desk.forbids(banner)
            || !keeps_waiting(self.host.input_idle_ms(), 0.0)
        {
            return None;
        }
        let at = now(cx);
        if self.waiting.held.is_empty() {
            self.waiting.looked = at;
        }
        self.waiting.held.push(Held { notice: notice.clone(), since: at });
        self.schedule(window, cx);
        Some(Reply::Queued { ahead: self.waiting.held.len() - 1 })
    }

    pub(super) fn drop_alerts(&mut self, plugin: &str, cx: &mut Context<Self>) {
        self.waiting.stopped(plugin);
        self.missing.stopped(plugin);
        self.merging.stopped(plugin);
        self.drop_pointed(plugin, cx);
    }

    pub(super) fn prune_waiting(&mut self, cx: &mut Context<Self>) {
        let desk = &self.desk;
        let dropped = self.waiting.drain_forbidden(|banner| desk.forbids(banner));
        for notice in dropped {
            self.tell_gone(&notice.banner.plugin, &notice.banner.id, Closed::Withdrawn, cx);
        }
    }

    pub(super) fn take_waiting(&mut self, plugin: &str, id: &str, cx: &mut Context<Self>) {
        if let Some(at) = self.waiting.position(plugin, id) {
            self.waiting.held.remove(at);
            self.end_bundle(plugin, id, Closed::Withdrawn, cx);
            self.tell_gone(plugin, id, Closed::Withdrawn, cx);
        }
    }

    pub(super) fn let_waiting_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        if self.waiting.due_at().is_none_or(|due| at < due) {
            return;
        }
        self.waiting.looked = at;
        let idle = self.host.input_idle_ms();
        let on = self.reminders.settings.waits && !self.is_hidden();
        let held = std::mem::take(&mut self.waiting.held);
        let (kept, out): (Vec<_>, Vec<_>) = held.into_iter()
            .partition(|held| on && keeps_waiting(idle, at - held.since));
        self.waiting.held = kept;
        for held in out {
            let (plugin, id) = (held.notice.banner.plugin.clone(), held.notice.banner.id.clone());
            if !matches!(self.deliver(held.notice, window, cx), Reply::Shown | Reply::Queued { .. }) {
                self.end_bundle(&plugin, &id, Closed::Expired, cx);
                self.tell_gone(&plugin, &id, Closed::Expired, cx);
            }
        }
    }

    pub(super) fn tell_gone(&self, plugin: &str, id: &str, why: Closed, cx: &mut Context<Self>) {
        self.tell(Deed::BannerClosed { plugin: plugin.to_owned(), id: id.to_owned(), why }, cx);
    }
}

use std::collections::{BTreeSet, VecDeque};

use app_kit::{Lang, Tone, text::Span};
use app_shell_core::{
    arbiter::{
        attention::{Cause, Interrupt},
        banner::{Banner, Button, LONGEST_MS},
        lane::Lane,
        form::{Place, mode_of},
        limits::{LINE_MAX, cut},
        notices::{Demotions, Mode, Notices},
    },
    bar::lanes::Side,
    open::session::OpenedBy,
};
use gpui::{App, Context, SharedString, Window};

use super::{Island, now};
use crate::{host::{LineEntry, Notice, TrailEntry}, words::Word};

mod pause;
pub(super) use pause::PauseFrame;

type Key = (String, String);

#[derive(PartialEq)]
struct Brief {
    key: Key,
    title: String,
    body: String,
    on: String,
    buttons: Vec<Button>,
}

impl Brief {
    fn of(notice: &Notice) -> Option<Self> {
        let banner = &notice.banner;
        if banner.stays() || banner.has_view || banner.sealed
            || !matches!(banner.cause, Cause::Plugin | Cause::Source(_))
        {
            return None;
        }
        Some(Self {
            key: (banner.plugin.clone(), banner.id.clone()),
            title: banner.title.clone(),
            body: banner.body.clone(),
            on: notice.on.clone(),
            buttons: banner.buttons.clone(),
        })
    }
}

pub(super) const QUIET: &str = "fuyu#pause-notices";

#[derive(Default)]
pub(super) struct Reminders {
    pub settings: Notices,
    configured: bool,
    button_state: Option<(bool, bool, Lang, bool)>,
    pub(super) pause: pause::Pause,
    saved: Demotions,
    pending: BTreeSet<String>,
    recent: VecDeque<(Brief, f64)>,
    seen: BTreeSet<Key>,
    revealed: Option<Key>,
    automatic: Option<(Key, f64)>,
    taken: Option<Key>,
}

impl Island {
    pub fn configure_notices(
        &mut self,
        settings: Notices,
        saved: Demotions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let demotions_changed = self.reminders.saved != saved;
        for plugin in self.reminders.saved.keys() {
            if !saved.contains_key(plugin) {
                self.desk.restore(plugin);
            }
        }
        for (plugin, demotion) in &saved {
            self.reminders.pending.remove(plugin);
            self.desk.remember_demotion(plugin, *demotion);
        }
        self.reminders.saved = saved;
        self.reminders.configured = true;
        let mut settings = settings.cleaned();
        settings.paused = self.configured_pause(settings.paused, window, cx);
        self.reminders.settings = settings;
        self.away.paused = self.reminders.settings.paused;
        if self.away.paused {
            self.look_where(cx);
        }
        let wishes = self.reminders.settings.wishes.clone();
        self.desk.set_wishes(wishes);
        self.prune_bundles(window, cx);
        self.prune_waiting(cx);
        self.prune_pointed(cx);
        let told = self.desk.enforce_wishes(now(cx));
        self.hear(told, cx);
        if demotions_changed {
            self.sync_hover_entries(cx);
        }
        self.changed(window, cx);
    }

    pub(super) fn check_demotion(&mut self, plugin: &str, cx: &mut Context<Self>) {
        if let Some(demotion) = self.desk.demotion(plugin)
            && !self.reminders.saved.contains_key(plugin)
            && self.reminders.pending.insert(plugin.to_owned())
        {
            self.host.demoted(plugin.to_owned(), demotion, cx);
            self.drop_forbidden_bundles(cx);
            self.prune_waiting(cx);
            self.prune_pointed(cx);
            let told = self.desk.enforce_wishes(now(cx));
            self.hear(told, cx);
            self.sync_hover_entries(cx);
        }
    }

    pub(super) fn quiet_button(&mut self, cx: &App) {
        self.trail.retain(|item| item.key != QUIET);
        self.reminders.button_state = None;
        self.sync_quiet_button(cx);
    }

    pub(super) fn sync_quiet_button(&mut self, cx: &App) {
        let state = (self.reminders.configured && self.reminders.settings.quiet_button)
            .then(|| (self.away.paused, self.away.yielding.quiet, Self::theme(cx).lang, self.reminders.pause.saving()));
        if self.reminders.button_state == state {
            return;
        }
        self.reminders.button_state = state;
        let Some((manual, automatic, lang, saving)) = state else {
            self.trail.pop_if(|entry| entry.key == QUIET);
            self.reminders.pause.retire_button();
            self.recheck_trail();
            return;
        };
        let (word, icon, tone) = match (saving, manual, automatic) {
            (true, _, _) => (Word::SavingPause, "hourglass", Tone::Dim),
            (_, false, false) => (Word::PauseNotices, "bell", Tone::Dim),
            (_, true, false) => (Word::ResumeNotices, "bell-off", Tone::Warn),
            (_, false, true) => (Word::PauseDuringQuiet, "moon", Tone::Info),
            (_, true, true) => (Word::EndManualPause, "circle-pause", Tone::Warn),
        };
        let name = word.shared(lang);
        if let Some(entry) = self.trail.last_mut().filter(|entry| entry.key == QUIET) {
            entry.name = name;
            entry.icon = Some(icon.into());
            entry.tone = tone;
            return;
        }
        self.trail.push(TrailEntry {
            key: QUIET.into(),
            plugin: "fuyu".into(),
            name,
            icon: Some(icon.into()),
            text: Default::default(),
            sung: None,
            time: None,
            progress: None,
            tone,
            lane: Lane::Ambient,
            side: Side::Right,
            center: false,
            rank: 0,
            page: None,
        });
    }
}

impl Reminders {
    pub(super) fn duplicate(&mut self, notice: &Notice, now: f64) -> bool {
        self.recent.retain(|(_, until)| *until > now);
        Brief::of(notice).is_some_and(|brief| self.recent.iter().any(|(one, _)| *one == brief))
    }

    pub(super) fn closed(&mut self, notice: &Notice, now: f64) {
        let banner = &notice.banner;
        let seen = self.seen.remove(&(banner.plugin.clone(), banner.id.clone()));
        self.revealed.take_if(|(plugin, id)| banner.is(plugin, id));
        self.taken.take_if(|(plugin, id)| banner.is(plugin, id));
        if seen && let Some(brief) = Brief::of(notice) {
            if self.recent.len() >= 256 {
                self.recent.pop_front();
            }
            self.recent.push_back((brief, now + LONGEST_MS));
        }
    }

    pub(super) fn stopped(&mut self, plugin: &str) {
        self.recent.retain(|(brief, _)| brief.key.0 != plugin);
        self.seen.retain(|(owner, _)| owner != plugin);
    }

    pub(super) fn first_seen(&mut self, banner: &Banner) -> bool {
        self.seen.insert((banner.plugin.clone(), banner.id.clone()))
    }

    pub(super) fn is_revealed(&self, banner: &Banner) -> bool {
        self.revealed.as_ref().is_some_and(|(plugin, id)| banner.is(plugin, id))
    }

    pub(super) fn panel_due(&self) -> Option<f64> {
        self.automatic.as_ref().map(|(_, until)| *until)
    }

    fn end_panel(&mut self) -> Option<Key> {
        self.automatic.take().map(|(key, _)| key)
    }
}

impl Island {
    pub(super) fn previews(&self, banner: &Banner) -> bool {
        !self.is_open() && !self.is_tucked()
            && !self.flashing() && self.mode_of(banner) == Mode::Line
            && !(banner.title.is_empty() && banner.body.is_empty())
            && !self.reminders.is_revealed(banner)
    }

    pub(super) fn mode_of(&self, banner: &Banner) -> Mode {
        if self.is_brief(banner) {
            return if self.shows_column() { Mode::Banner } else { Mode::Peek };
        }
        let place = Place {
            content: self.settings.closed.acts_as(),
            upright: self.shows_column(),
            flips: self.turns_an_item(),
            just_acted: self.just_acted(),
        };
        mode_of(&self.reminders.settings, banner, place)
    }

    pub(super) fn notice_preview(&self) -> Option<LineEntry> {
        let banner = self.desk.banners().shown().filter(|banner| self.previews(banner))?;
        let notice = self.notices.iter().find(|one| one.banner.is(&banner.plugin, &banner.id))?;
        let text = cut(&format!("{}  {}", banner.title, banner.body), LINE_MAX);
        Some(LineEntry {
            key: format!("notice {}#{}", banner.plugin, banner.id).into(),
            plugin: banner.plugin.clone().into(),
            name: SharedString::default(),
            spans: vec![Span::new(text)],
            lane: banner.lane,
            icon: notice.icon.clone(),
            page: notice.page.clone(),
            ..LineEntry::default()
        })
    }

    pub(super) fn press_preview(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.notice_preview().is_none_or(|preview| preview.key != *key) {
            return;
        }
        let Some(banner) = self.desk.banners().shown() else { return };
        let (plugin, id) = (banner.plugin.clone(), banner.id.clone());
        self.reveal_or_open(plugin, id, window, cx);
    }

    pub(super) fn reveal_or_open(&mut self, plugin: String, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let has_buttons = self.desk.banners().banner(&plugin, &id).is_none_or(|banner| !banner.buttons.is_empty());
        if !has_buttons
            && self.notices.iter().any(|one| one.banner.is(&plugin, &id) && self.can_open_notice(one))
        {
            self.open_banner(&plugin, &id, window, cx);
        } else {
            self.reveal(plugin, id, window, cx);
        }
    }

    pub(super) fn reveal(&mut self, plugin: String, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reminders.revealed = Some((plugin, id));
        self.changed(window, cx);
    }

    pub(super) fn take_over_panel(&mut self) {
        if let Some(key) = self.reminders.end_panel() {
            self.reminders.taken = self.desk.banners().shown()
                .filter(|banner| banner.is(&key.0, &key.1))
                .map(|_| key);
            self.desk.stop_pulling();
        }
    }

    pub(super) fn close_notice_panel(&mut self, cx: &mut Context<Self>) {
        let at = now(cx);
        if let Some((plugin, id)) = self.reminders.end_panel() {
            self.desk.stop_pulling();
            if self.desk.banners().shown().is_some_and(|banner| banner.is(&plugin, &id) && !banner.stays()) {
                let told = self.desk.dismiss(&plugin, &id, at);
                self.hear(told, cx);
                self.check_demotion(&plugin, cx);
            }
        } else if let Some((plugin, id)) = self.reminders.taken.take()
            && self.desk.banners().shown().is_some_and(|banner| banner.is(&plugin, &id))
        {
            let told = self.desk.looked_away(at);
            self.hear(told, cx);
        }
    }

    pub(super) fn present_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        let done = self.reminders.automatic.as_ref().is_some_and(|((plugin, id), until)| {
            at >= *until || self.is_hidden() || self.desk.is_quiet()
                || self.desk.banners().shown().is_none_or(|shown| !shown.is(plugin, id))
        });
        if done {
            self.take_over_panel();
            if self.session.opened_by() == Some(OpenedBy::Plugin)
                && !self.collapse_rules().held && self.session.close()
            {
                self.closed(window, cx);
            }
        }
        if self.desk.is_quiet() || self.is_hidden() {
            return;
        }
        let (banner, target, key) = loop {
            let Some(banner) = self.desk.banners().shown() else { return };
            let key = (banner.plugin.clone(), banner.id.clone());
            if !self.reminders.seen.insert(key.clone()) {
                return;
            }
            let banner = banner.clone();
            self.start_lights(&banner, at, cx);
            let target = self.mode_of(&banner);
            if !matches!(target, Mode::Glance | Mode::Ripple) {
                break (banner, target, key);
            }
            if target == Mode::Ripple {
                self.start_ripple(&key.0, &key.1, at, cx);
            }
            let told = self.desk.looked_away(at);
            self.hear(told, cx);
        };
        if !self.flashing() && target == Mode::Panel && !self.is_open() && !self.locked
            && let Some(page) = self.page_of(&banner.plugin)
            && self.book().order().into_iter().any(|key| page == key)
            && self.desk.accompany(Interrupt::Expand, at)
        {
            let until = self.desk.panel_until(self.reminders.settings.panel_seconds, at);
            self.reminders.automatic = Some((key, until));
            self.desk.pulled_out(&banner.plugin, banner.cause, at);
            self.away.tuck.show();
            self.session.open(OpenedBy::Plugin);
            self.opened(Some(&page), window, cx);
        }
    }
}

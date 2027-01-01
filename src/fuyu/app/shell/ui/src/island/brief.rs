use std::time::{Duration, UNIX_EPOCH};

use app_kit::{Theme, Tone, icon::IconSource};
use app_shell_core::arbiter::{
    attention::Cause,
    banner::{Banner, Closed},
    desk::Reply,
    form::{BRIEF_LINES, BRIEF_MS, is_away, is_back, is_ordinary},
    limits::cut,
};
use gpui::{Context, Task, Window};

use super::{Island, now};
use crate::{host::Notice, words::{away_for, more_banners}};

const HOST: &str = "fuyu";
const ID: &str = "welcome-back";
const LOOK: Duration = Duration::from_secs(2);
const LINE: usize = 24;
pub(super) const NOW_PAGE: &str = "fuyu#now";

struct Leave {
    since: f64,
    lines: Vec<String>,
    count: usize,
    _watch: Task<()>,
}

#[derive(Default)]
pub(super) struct Brief(Option<Leave>);

impl Island {
    pub(super) fn is_brief(&self, banner: &Banner) -> bool {
        banner.is(HOST, ID)
    }

    pub(super) fn keep_for_later(&mut self, notice: &Notice, window: &mut Window, cx: &mut Context<Self>) -> Option<Reply> {
        let banner = &notice.banner;
        if !self.reminders.settings.brief || !is_ordinary(banner) || self.picture.is_some() || self.is_hidden()
            || self.desk.is_quiet() || !self.desk.switches(&banner.plugin).interrupts
            || self.desk.wishes_off(&banner.plugin, &banner.id)
            || self.desk.banners().position(&banner.plugin, &banner.id).is_some()
        {
            return None;
        }
        let idle = self.host.input_idle_ms();
        if !is_away(idle, self.host.is_screen_locked()) {
            return None;
        }
        if self.brief.0.is_none() {
            self.brief.0 = Some(Leave {
                since: now(cx) - idle.unwrap_or(0.0),
                lines: Vec::new(),
                count: 0,
                _watch: Self::watch_for_return(window, cx),
            });
        }
        if let Some(leave) = &mut self.brief.0 {
            let words = if banner.title.is_empty() { &banner.body } else { &banner.title };
            leave.lines.truncate(BRIEF_LINES - 1);
            leave.lines.insert(0, cut(words, LINE));
            leave.count += 1;
        }
        self.keep_missed(notice);
        self.sync_hover_entries(cx);
        self.tell_gone(&banner.plugin, &banner.id, Closed::Expired, cx);
        Some(Reply::Queued { ahead: 0 })
    }

    fn watch_for_return(window: &Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |island, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let back = island.update(cx, |island, _| {
                    is_back(island.host.input_idle_ms(), island.host.is_screen_locked())
                });
                match back {
                    Ok(false) => {}
                    Ok(true) => break,
                    Err(_) => return,
                }
            }
            drop(island.update_in(cx, |island, window, cx| {
                cx.defer_in(window, Self::welcome_back);
                island.brief.0.is_some()
            }));
        })
    }

    pub fn look_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.welcome_back(window, cx);
    }

    fn welcome_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(leave) = self.brief.0.take() else { return };
        if !self.reminders.settings.brief || self.is_hidden() || self.desk.is_quiet() || self.is_open() {
            return;
        }
        let lang = Theme::of(cx).lang;
        let minutes = ((now(cx) - leave.since) / 60_000.0).max(1.0) as u64;
        let more = leave.count - leave.lines.len();
        let mut body = leave.lines.join(" · ");
        if more > 0 {
            body = format!("{body} · {}", more_banners(more, lang));
        }
        let at = cx.background_executor().utc_now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let banner = Banner {
            plugin: HOST.to_owned(),
            id: ID.to_owned(),
            cause: Cause::UserEvent { at: at.as_secs_f64() * 1_000.0 },
            title: away_for(minutes, lang),
            body,
            lasts_ms: Some(BRIEF_MS),
            ..Banner::default()
        };
        let notice = Notice {
            banner,
            icon: Some(IconSource::Name("bell".into())),
            tone: Tone::Info,
            page: Some(NOW_PAGE.into()),
            ..Notice::default()
        };
        self.deliver(notice, window, cx);
    }

    pub(super) fn open_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_hover_entries(cx);
        self.show_now(now(cx));
        self.changed(window, cx);
    }
}


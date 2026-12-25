use std::collections::BTreeMap;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env};
use fuyu_system_base::timer::{Wait};
use fuyu_system_desktop::apps::{App, AppsV1};
use fuyu_system_desktop::windows::{Window, WindowsV1};
use fuyu_system_integration::notify::{
    Access, Badges, Icons, MAX_RULES, Notice, Notices, NotifyV1, Rule, Wanted,
};

use crate::uses::{AppCalls, TimerCalls};
use crate::book::{Item, Kind, Mark};
use crate::dock::unread_of;
use crate::flash::TOGETHER_MS;
use crate::source::{Flash, SOURCES, Spec, is_repair_test, of_sender, spec};
use crate::words::cut;
use crate::{Act, MessagesPlugin, Run, code, now};

const TITLE: usize = 120;
const WORDS: usize = 4_000;
const PICKED_WORDS: usize = 300;
const SURE_MS: u64 = 4_000;
const HINT: &str = "hint";
const COUNT: &str = "count";

fn mark(notice: &Notice) -> Mark {
    (notice.id, notice.at_ms)
}

fn words(notice: &Notice, picked: bool) -> (String, String) {
    let mut texts = notice
        .texts
        .iter()
        .map(|text| text.trim())
        .filter(|text| !text.is_empty());
    let title = texts.next().unwrap_or_default();
    let body = texts.collect::<Vec<_>>().join("\n");
    (
        cut(title, TITLE),
        cut(&body, if picked { PICKED_WORDS } else { WORDS }),
    )
}

fn sign(source: &str, id: &str, kind: Kind, at_ms: i64) -> Item {
    Item {
        id: id.to_owned(),
        source: source.to_owned(),
        title: String::new(),
        body: String::new(),
        at_ms,
        seen: false,
        code: None,
        kind,
        mark: None,
        handed: false,
    }
}

impl MessagesPlugin {
    fn specs_on<'a>(&self, env: &'a Env) -> impl Iterator<Item = &'static Spec> + use<'a> {
        SOURCES.iter().filter(|spec| env.setting(spec.id))
    }

    pub(crate) fn follow_sources(&mut self, cx: &mut Cx<Act>) {
        let on = self.sources_on(cx);
        let keep = |source: &str| on.iter().any(|id| id == source);
        self.marks.keep_sources(keep);
        self.dock.retain(|source, _| keep(source));
        self.badge_texts.retain(|source, _| keep(source));
        self.flashes.keep_sources(keep);
        self.book.keep_sources(keep);
        if self.filter.as_ref().is_some_and(|filter| !keep(filter)) {
            self.filter = None;
        }
        if cx.system() == "windows" {
            self.follow_others(cx);
            self.follow_flashes(cx);
        } else {
            self.follow_badges(cx);
        }
    }

    fn follow_others(&mut self, cx: &mut Cx<Act>) {
        let picked = self.picked.iter().map(|picked| Rule::Id(picked.id.clone()));
        let rules: Vec<Rule> = self
            .specs_on(cx)
            .flat_map(Spec::asks)
            .chain(picked)
            .take(MAX_RULES)
            .collect();
        if rules == self.rules {
            return;
        }
        if let Some(watch) = self.others.take() {
            cx.unwatch(watch);
        }
        if rules.is_empty() {
            self.access = None;
        } else {
            self.others = Some(cx.watch(
                NotifyV1::others(),
                Wanted {
                    from: rules.clone(),
                },
                Act::Notices,
            ));
        }
        self.rules = rules;
    }

    fn follow_flashes(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.specs_on(cx).any(|spec| spec.flash != Flash::Never);
        match self.flashing.take() {
            Some(watch) if !wanted => cx.unwatch(watch),
            None if wanted => {
                self.flashing = Some(cx.watch(WindowsV1::flashed(), (), Act::Flashed))
            }
            same => self.flashing = same,
        }
    }

    fn follow_badges(&mut self, cx: &mut Cx<Act>) {
        let icons: Vec<String> = self
            .specs_on(cx)
            .flat_map(|spec| spec.bundles)
            .map(|bundle| (*bundle).to_owned())
            .collect();
        if icons == self.icons {
            return;
        }
        if let Some(watch) = self.badges.take() {
            cx.unwatch(watch);
        }
        if icons.is_empty() {
            self.access = None;
        } else {
            self.badges = Some(cx.watch(
                NotifyV1::badges(),
                Icons {
                    apps: icons.clone(),
                },
                Act::Badges,
            ));
        }
        self.icons = icons;
    }

    pub(crate) fn listen_again(&mut self, cx: &mut Cx<Act>) {
        self.rules.clear();
        self.icons.clear();
        self.follow_sources(cx);
    }

    pub(crate) fn told_of_run(&mut self, same: bool, cx: &mut Cx<Act>) {
        if !same {
            self.marks.forget_all();
            self.dock.clear();
        }
        self.run = Run::Going;
        if let Some(notices) = self.early_notices.take() {
            self.told_of_notices(notices, cx);
        }
        if let Some(badges) = self.early_badges.take() {
            self.told_of_badges(badges, cx);
        }
    }

    fn source_of(&self, notice: &Notice, env: &Env) -> Option<String> {
        if let Some(spec) = of_sender(&notice.sender) {
            return env.setting::<bool>(spec.id).then(|| spec.id.to_owned());
        }
        self.picked
            .iter()
            .find(|picked| picked.is(&notice.sender.id))
            .map(|picked| picked.source())
    }

    pub(crate) fn told_of_notices(&mut self, told: Notices, cx: &mut Cx<Act>) {
        if matches!(self.run, Run::Asking) {
            self.early_notices = Some(told);
            return;
        }
        self.access = Some(told.access);
        if told.access != Access::Allowed {
            self.marks.forget_all();
            self.book.clear(Some("qq"));
            return;
        }
        let mut there: BTreeMap<String, Vec<&Notice>> = BTreeMap::new();
        for notice in told
            .notices
            .iter()
            .filter(|notice| !is_repair_test(&notice.texts))
        {
            if let Some(source) = self.source_of(notice, cx) {
                there.entry(source).or_default().push(notice);
            }
        }
        let heard = self
            .specs_on(cx)
            .filter(|spec| !spec.rules.is_empty())
            .map(|spec| spec.id.to_owned());
        let heard: Vec<String> = heard
            .chain(self.picked.iter().map(|picked| picked.source()))
            .collect();
        let mut fresh = Vec::new();
        for source in heard {
            let notices = there.remove(&source).unwrap_or_default();
            let news = self
                .marks
                .news(&source, notices.iter().map(|notice| mark(notice)).collect());
            for notice in notices {
                if news.contains(&mark(notice)) {
                    fresh.push(self.take_notice(&source, notice, cx));
                } else {
                    self.change_notice(&source, notice);
                }
            }
        }
        self.tell(fresh, cx);
    }

    fn take_notice(&mut self, source: &str, notice: &Notice, env: &Env) -> (String, String) {
        let at_now = now(env);
        let (title, body) = words(notice, spec(source).is_none());
        let code = code::find(&title, &body);
        let title = if title.is_empty() {
            self.name(source, env)
        } else {
            title
        };
        let at_ms = if notice.at_ms > 0 {
            notice.at_ms.min(at_now)
        } else {
            at_now
        };
        self.book.remove(source, |item| {
            let just_flashed = item.kind == Kind::Hint && at_now - item.at_ms <= TOGETHER_MS;
            let replaced = item.mark.is_some_and(|(id, _)| id == notice.id);
            !just_flashed && !replaced
        });
        self.flashes.words_came(source, at_now);
        let id = format!("n{}-{}", notice.id, notice.at_ms);
        self.book.put(Item {
            title,
            body,
            code,
            mark: Some(mark(notice)),
            ..sign(source, &id, Kind::Words, at_ms)
        });
        (source.to_owned(), id)
    }

    fn change_notice(&mut self, source: &str, notice: &Notice) {
        let (title, body) = words(notice, spec(source).is_none());
        let Some(item) = self.book.by_mark(source, mark(notice)) else {
            return;
        };
        if item.body != body || (item.title != title && !title.is_empty()) {
            item.code = code::find(&title, &body);
            item.body = body;
            if !title.is_empty() {
                item.title = title;
            }
        }
    }

    pub(crate) fn told_of_badges(&mut self, told: Badges, cx: &mut Cx<Act>) {
        if matches!(self.run, Run::Asking) {
            self.early_badges = Some(told);
            return;
        }
        self.access = Some(told.access);
        if told.access != Access::Allowed {
            return;
        }
        let at = now(cx);
        let mut fresh = Vec::new();
        let specs: Vec<&Spec> = self.specs_on(cx).collect();
        for spec in specs {
            let source = spec.id.to_owned();
            let badge = told
                .badges
                .iter()
                .find(|badge| badge.running && spec.bundles.contains(&badge.app.as_str()));
            let dock = self.dock.entry(source.clone()).or_default();
            let Some(badge) = badge else {
                self.badge_texts.remove(&source);
                dock.out_of_sight();
                continue;
            };
            self.badge_texts.insert(source.clone(), badge.text.clone());
            let Some(unread) = unread_of(&badge.text) else {
                if dock.has_count() {
                    self.make_sure(source, cx);
                } else {
                    dock.cleared(at);
                }
                continue;
            };
            if dock.grew_to(unread, at) {
                self.book.remove(&source, |item| item.id != COUNT);
                self.book.put(sign(&source, COUNT, Kind::Count(unread), at));
                fresh.push((source, COUNT.to_owned()));
            } else {
                self.book
                    .change(&source, COUNT, |item| item.kind = Kind::Count(unread));
            }
        }
        self.tell(fresh, cx);
    }

    fn make_sure(&self, source: String, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerCalls>();
        cx.run(
            async move {
                timer
                    .wait(Caller::default(), Wait { millis: SURE_MS })
                    .await
            },
            |_| Act::BadgeGone(source),
        );
    }

    pub(crate) fn badge_gone(&mut self, source: &str, cx: &mut Cx<Act>) {
        let at = now(cx);
        if self
            .badge_texts
            .get(source)
            .is_none_or(|text| unread_of(text).is_some())
        {
            return;
        }
        if let Some(dock) = self.dock.get_mut(source) {
            dock.cleared(at);
        }
        if cx.setting("autoClear") {
            self.book.looked_at(source, at);
        }
    }

    pub(crate) fn flashed(&mut self, window: Window, cx: &mut Cx<Act>) {
        let Some(app) = window.app else { return };
        let Some(spec) = self
            .specs_on(cx)
            .find(|spec| spec.flash != Flash::Never && spec.is_program(&app))
        else {
            return;
        };
        let source = spec.id.to_owned();
        if let Some(front) = self.front.clone() {
            return self.flash(source, front, cx);
        }
        let apps = cx.service::<AppCalls>();
        cx.run(
            async move { apps.front(Caller::default(), ()).await },
            |front| Act::Flash(source, front.unwrap_or_default()),
        );
    }

    pub(crate) fn flash(&mut self, source: String, front: Option<App>, cx: &mut Cx<Act>) {
        let Some(spec) = spec(&source).filter(|spec| cx.setting(spec.id)) else {
            return;
        };
        if front.is_some_and(|front| spec.is_program(&front)) {
            return;
        }
        let at = now(cx);
        let hint_there = self.book.find(&source, HINT).is_some();
        if self.flashes.is_news(&source, spec.flash, hint_there, at) {
            self.book.remove(&source, |item| item.id != HINT);
            self.book.put(sign(&source, HINT, Kind::Hint, at));
            self.tell(vec![(source, HINT.to_owned())], cx);
        }
    }

    fn is_front(&self, source: &str, app: Option<&App>) -> bool {
        let Some(app) = app else { return false };
        match spec(source) {
            Some(spec) => spec.is_program(app),
            None => self.picked.iter().any(|picked| {
                picked.source() == source && app.is_one_of(std::slice::from_ref(&picked.name))
            }),
        }
    }

    pub(crate) fn told_of_front(&mut self, app: Option<App>, cx: &mut Cx<Act>) {
        let Some(before) = self.front.replace(app.clone()) else {
            return;
        };
        for source in self.sources_on(cx) {
            if self.is_front(&source, app.as_ref()) && !self.is_front(&source, before.as_ref()) {
                self.flashes.forget(&source);
                self.book.looked_at(&source, now(cx));
            }
        }
    }

    pub(crate) fn follow_front(&mut self, cx: &mut Cx<Act>) {
        let wanted = cx.setting("autoClear") && self.book.has_program_items();
        match self.fronts.take() {
            Some(watch) if !wanted => {
                cx.unwatch(watch);
                self.front = None;
            }
            None if wanted => self.fronts = Some(cx.watch(AppsV1::front(), (), Act::Front)),
            same => self.fronts = same,
        }
    }
}

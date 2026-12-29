pub(super) mod confirm;
pub(super) mod docks;
pub(super) mod gestures;

use std::{path::PathBuf, sync::Arc};
use std::{collections::HashMap, time::Duration};

use app_kit::{
    Lang, Theme, Tone,
    button::Button,
    empty::{Empty, EmptyKind},
    form::{Control, Field, FormEvent, FormSpec, FormTyped, Section, Value},
    unit,
};
use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    AnyElement, AppContext, Context, IntoElement, ParentElement, SharedString, Styled, Task, Window, div,
};

use super::{FreshSettings, before::Before, body::said, motion, pages, undo::{MOST, UndoOf}, ways};
use crate::{
    Source, Watching, Word, commands, deputy, desktop,
    pages::{self as old, NETWORK, PERMISSIONS, PROVIDERS, SHORTCUTS},
    permissions, phones, proxy, spec, startup, updates,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Saved,
    Saving(u64),
    Writing(u64),
    Waiting,
    Cleared,
    Missed,
}

impl Stage {
    fn word(self) -> Word {
        match self {
            Self::Saved => Word::SavedSetting,
            Self::Saving(_) | Self::Writing(_) => Word::SavingSetting,
            Self::Waiting => Word::TableWaits,
            Self::Cleared => Word::SecretCleared,
            Self::Missed => Word::UndoFailed,
        }
    }
}

struct Done {
    page: SharedString,
    key: SharedString,
    title: SharedString,
    from: Option<Before>,
    gesture: Option<gestures::Saved>,
    dock: Option<docks::Saved>,
    undone: bool,
    stage: Stage,
}

impl Done {
    fn is_of(&self, plugin: &str) -> bool {
        spec::parts(&self.key).is_some_and(|(owner, _)| owner == plugin)
    }
}

const MANY: usize = 16;
const HOME_PAGE: &str = "fuyu#home";
const ROWS: [&str; 4] = ["desktop/card/", "tray/card/", docks::PREFIX, "island/collapse_by_page."];

#[derive(Default)]
pub(super) struct Topics {
    docks: docks::State,
    gestures: gestures::State,
    pub(in crate::fresh) confirm: Option<confirm::ConfirmAction>,
    done: Option<Done>,
    older: Vec<Done>,
    typed: HashMap<SharedString, Value>,
    replay: Option<Task<()>>,
    watching: Option<(Watching, Task<()>)>,
}

fn spread(field: &mut Field) {
    if let Control::Select { options, value, .. } = &field.control {
        field.control = Control::Choice { options: options.clone(), value: value.clone(), cards: false };
    }
}

fn keeps_help(key: &str, island: &app_shell_core::settings::IslandSettings) -> bool {
    key == "island/collapse" && island.collapse == app_shell_core::open::collapse::CollapseMode::Outside
        || key == "island/gestures.double_click" && island.gestures.double_click != app_shell_core::bar::gestures::Gesture::Nothing
        || key.starts_with("island/scenes.apps.action.")
}

impl FreshSettings {
    pub(super) fn topic_sections(&self, lang: Lang) -> Vec<Section> {
        if self.at == pages::HOME {
            if self.side_shown() == app_shell_core::settings::Side::Peek {
                let mut sections = old::find("opening").map(|page| page.sections(&self.known.now(lang))).unwrap_or_default();
                for section in &mut sections {
                    section.fields.retain(|field| field.key.starts_with("island/peek.") || field.key == "island/peek_auto_expand_ms");
                }
                sections.retain(|section| !section.fields.is_empty());
                return sections;
            }
            let mut sections = self.idle_sections(lang);
            sections.extend(self.moved_sections("bar", lang).map(|section| Section { title: Word::BarLooks.shared(lang), ..section }));
            return sections;
        }
        let now = self.known.now(lang);
        let mut sections: Vec<_> = pages::sources(&self.at).iter().filter_map(|id| old::find(id)).flat_map(|page| page.sections(&now)).collect();
        for section in &mut sections {
            section.fields.retain(|field| pages::stays(&self.at, &field.key) && !pages::is_placed_at_home(&field.key) && !Self::is_in_about_head(&field.key) && pages::moved(&field.key).is_none());
        }
        sections.retain(|section| !section.fields.is_empty());
        match self.at.as_ref() {
            pages::BAR | pages::OPEN_PANEL | pages::GLANCE_SIZE => {
                if let Some(first) = sections.first_mut() {
                    first.title = pages::title(&self.at, &[], lang, &self.panels.layout);
                }
            }
            pages::MOTION => sections.iter_mut().flat_map(|section| &mut section.fields).filter(|field| field.key == "island/motion.preset").for_each(spread),
            _ => {}
        }
        match self.at.as_ref() {
            pages::OPEN_PANEL => sections.extend(self.moved_sections(old::LOOK, lang)),
            page if pages::gathers(page) => {
                let from = if page == pages::GESTURES { ["bar", SHORTCUTS, "opening", "tuck"] } else { ["opening", "tuck", "bar", SHORTCUTS] };
                sections = from.into_iter().flat_map(|from| self.moved_sections(from, lang)).collect();
                let name = pages::title(page, &[], lang, &self.panels.layout);
                for section in sections.iter_mut().filter(|section| section.title == name) {
                    section.title = SharedString::default();
                }
            }
            _ => {}
        }
        sections.retain(|section| !section.fields.is_empty());
        if self.at == PROVIDERS && !sections.is_empty() && !self.known.facts.hooks.iter().any(|hook| hook.able.len() > 1) {
            let none = Control::Status { text: Word::DefaultsNone.shared(lang), tone: Tone::Dim };
            sections.push(Section {
                fields: vec![
                    Field::new("defaults/none", crate::spec::text(lang, "审批接管", "Approval handlers"), none)
                        .help(crate::spec::text(lang, "多个插件支持同一 AI 的审批时，在这里挑一个", "When multiple plugins handle approvals for the same AI, choose one here")),
                ],
                ..Section::default()
            });
        }
        if pages::is_tab(&self.at) {
            for section in &mut sections {
                section.hint = SharedString::default();
                for field in &mut section.fields {
                    if !keeps_help(&field.key, &self.known.island) {
                        field.help = SharedString::default();
                    }
                }
            }
        }
        for section in &mut sections {
            self.tidy_plugins(section, lang);
        }
        if self.at == old::WINGS && !crate::wings::is_on(&self.known.wings) && let Some(section) = sections.first_mut() {
            section.hint = Word::WingsOffHint.text(lang).replace("{}", &self.known.facts.pages.len().to_string()).into();
        }
        if self.at == super::open_apps::PAGE {
            self.offer_apps(&mut sections, lang);
        }
        if pages::is_shortcuts(&self.at) {
            let is_habit = |section: &Section| section.fields.iter().all(|field| matches!(field.control, app_kit::form::Control::Toggle(_)));
            for section in sections.iter_mut().filter(|section| is_habit(section)) {
                section.title = Word::KeysArrows.shared(lang);
            }
            sections.sort_by_key(is_habit);
            self.known.lock_keys(sections.iter_mut().flat_map(|section| &mut section.fields), lang);
        }
        sections
    }

    fn moved_sections(&self, from: &str, lang: Lang) -> impl Iterator<Item = Section> + use<'_> {
        let made = old::find(from).map(|page| page.sections(&self.known.now(lang))).unwrap_or_default();
        made.into_iter().filter_map(|mut section| {
            section.fields.retain(|field| pages::moved(&field.key) == Some(self.at.as_ref()) || pages::card_of(&self.at) == Some(field.key.as_ref()));
            (!section.fields.is_empty()).then_some(section)
        })
    }

    fn tidy_plugins(&self, section: &mut Section, lang: Lang) {
        let place = |field: &app_kit::form::Field| ROWS.iter().find_map(|rows| field.key.strip_prefix(rows)).map(str::to_owned);
        if section.fields.is_empty() || !section.fields.iter().all(|field| place(field).is_some()) {
            return;
        }
        section.fields.sort_by_cached_key(|field| {
            let home = match field.key.strip_prefix(docks::PREFIX) {
                Some(page) => page == HOME_PAGE,
                None => field.key.ends_with(HOME_PAGE),
            };
            (!home, self.order_of(&field.title, lang))
        });
        let facts = &self.known.facts;
        for field in &mut section.fields {
            if docks::handles(&field.key) {
                field.title = docks::label(facts, &field.key, &field.title, lang);
                continue;
            }
            let owner = place(field).map(|key| super::places::rows::owner(&key, &facts.cards)).unwrap_or_default();
            if field.help.is_empty() && let Some(apart) = facts.card(&owner).and_then(|card| facts.told_apart(card, |_| true, lang)) {
                field.help = apart;
            }
        }
    }

    pub(super) fn topic_spec(&self, theme: &Theme) -> Option<FormSpec> {
        let lang = theme.lang;
        if pages::sources(&self.at).is_empty() && !pages::gathers(&self.at) {
            return None;
        }
        let mut sections = self.topic_sections(lang);
        if pages::has_ways(&self.at) {
            for section in &mut sections {
                section.fields.retain(|field| !pages::is_card(&field.key));
            }
            ways::exceptions(&mut sections, self.known.island.collapse, lang);
            sections.retain(|section| !section.fields.is_empty());
        }
        if self.at == pages::MOTION {
            motion::beside_cards(&mut sections, self.curves_open, theme, self.known.island.motion);
        }
        if self.at == pages::GESTURES {
            self.bind_gestures(&mut sections, lang);
        } else if self.at == old::WINGS {
            self.bind_docks(&mut sections, lang);
        }
        let grows = matches!(self.at.as_ref(), old::DESKTOP | old::WINGS | old::TRAY);
        let rows: usize = sections.iter().map(|section| section.fields.len()).sum();
        Some(FormSpec {
            name: pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout),
            sections,
            search: self.at == pages::PLUGIN_KEYS || grows && rows > if self.at == old::TRAY { MANY / 2 } else { MANY },
        })
    }

    pub(super) fn leave_topic(&mut self, stays: bool) {
        if !stays {
            self.forget_topic();
            self.topics.gestures.leave();
        }
        self.topics.docks.leave();
        self.topics.watching = None;
        self.topics.replay = None;
        if self.at == super::backup::PAGE {
            self.leave_backups();
        }
    }

    pub(super) fn watch_topic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_stage(window, cx);
        if self.at == old::TROUBLE {
            self.read_report(window, cx);
        }
        if self.at == super::backup::PAGE {
            self.read_backups(cx);
        }
        if self.at != PERMISSIONS || self.topics.watching.is_some() {
            return;
        }
        let (tell, mut told) = unbounded();
        let Some(watching) = self.source.watch_permissions(Box::new(move || drop(tell.unbounded_send(())))) else { return };
        let follow = cx.spawn_in(window, async move |this, cx| {
            while told.next().await.is_some() {
                if this.update(cx, |this, cx| this.reload(cx)).is_err() {
                    return;
                }
            }
        });
        self.topics.watching = Some((watching, follow));
    }

    pub(super) fn read_permissions(&self, request: u64, window: &Window, cx: &mut Context<Self>) {
        let source = Arc::clone(&self.source);
        cx.spawn_in(window, async move |this, cx| {
            let Some(now) = cx.background_spawn(async move { source.slow_permissions() }).await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if request != this.reading.get() || now == this.known.facts.permissions {
                    return;
                }
                Arc::make_mut(&mut this.known.facts).permissions = now;
                if this.at == PERMISSIONS {
                    this.fill(window, cx);
                }
                this.panels.look_again(&this.known, cx);
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn tell(&mut self, write: impl FnOnce(&dyn Source) -> Result<Option<PathBuf>, String> + Send + 'static, window: &mut Window, cx: &mut Context<Self>) {
        self.changes += 1;
        self.problem = None;
        if pages::is_tab(&self.at) {
            let serial = self.changes;
            self.save(write, move |this, result, _, cx| {
                this.finish_write(serial, result.is_ok(), cx);
                match result {
                    Ok(None) => {}
                    Ok(Some(path)) => this.say_problem(Word::SetAside, &path.display().to_string(), cx),
                    Err(why) => {
                        this.say_problem(Word::NotSaved, &why, cx);
                        this.reload(cx);
                    }
                }
            }, window, cx);
        } else {
            self.send(Box::new(write), cx);
        }
        self.fill(window, cx);
        self.panels.look_again(&self.known, cx);
    }

    fn finish_write(&mut self, serial: u64, saved: bool, cx: &mut Context<Self>) {
        let stage = Stage::Writing(serial);
        let topics = &mut self.topics;
        if saved {
            for done in topics.older.iter_mut().chain(&mut topics.done).filter(|done| done.stage == stage) {
                done.stage = Stage::Saved;
            }
        } else {
            topics.older.retain(|done| done.stage != stage);
            if topics.done.as_ref().is_some_and(|done| done.stage == stage) {
                topics.done = topics.older.pop();
                self.undid(UndoOf::Topic);
            }
        }
        cx.notify();
    }

    pub(super) fn tab_writing(&self) -> bool {
        self.topics.done.as_ref().is_some_and(|done| matches!(done.stage, Stage::Writing(_)))
    }

    pub(super) fn topic_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let FormEvent::Change { key, value } = event && key.as_ref() == ways::ADD_PAGE {
            if let Some((key, value)) = ways::added(value, self.known.island.collapse) {
                self.topic_event(&FormEvent::Change { key, value }, window, cx);
            }
            return;
        }
        match event {
            FormEvent::Press(key) if key.as_ref() == deputy::OFF => self.choose_deputy(None, window, cx),
            FormEvent::Press(key) if desktop::is_remove(key) => {
                if let Some(id) = desktop::remove_id(key)
                    && let Some(write) = self.known.remove_desktop_card(id)
                {
                    self.tell(write, window, cx);
                    self.reload(cx);
                }
            }
            FormEvent::Press(key) if key.as_ref() == proxy::SAVE => {
                self.take_topic_typed();
                let lang = Theme::of(cx).lang;
                let pending_password = self.form.read(cx).secret_typed(proxy::PASSWORD, cx).map(|text| text.to_string());
                let has_pending_password = pending_password.is_some();
                let pasted_auth = self.known.draft.drops_credentials();
                let prev_proxy = self.known.proxy.clone();
                match self.known.save_proxy(pending_password) {
                    Ok((next, write)) => {
                        let title = if has_pending_password {
                            crate::row::say(("网络与密码", "Network and password"), lang)
                        } else {
                            Word::TabNetwork.shared(lang)
                        };
                        self.changes += 1;
                        self.problem = None;
                        self.save(
                            write,
                            move |this, result, window, cx| {
                                match result {
                                    Ok(aside) => {
                                        this.known.proxy = next.clone();
                                        this.known.draft = proxy::Draft::of(&next);
                                        if has_pending_password {
                                            Arc::make_mut(&mut this.known.facts).proxy_password = Some(true);
                                            this.form.update(cx, |form, cx| {
                                                form.clear_secret(proxy::PASSWORD, window, cx);
                                            });
                                        }
                                        this.remember(proxy::SAVE.into(), title, Some(Before::Proxy(Box::new(prev_proxy))), cx);
                                        if let Some(path) = aside {
                                            this.say_problem(Word::SetAside, &path.display().to_string(), cx);
                                        } else if pasted_auth {
                                            this.problem = Some(super::changes::Problem {
                                                what: crate::row::say(("链接里的账号和密码未自动保存", "Credentials in the link were not saved"), lang),
                                                why: crate::row::say(("请在「用户名」和「密码」栏重新填写并确认", "Re-enter and confirm them in User name and Password"), lang),
                                                is_note: true,
                                            });
                                        }
                                    }
                                    Err(why) => this.say_problem(Word::NotSaved, &why, cx),
                                }
                                this.fill(window, cx);
                                this.panels.look_again(&this.known, cx);
                                cx.notify();
                            },
                            window,
                            cx,
                        );
                    }
                    Err(why) => self.say_problem(Word::NotSaved, why.text(lang), cx),
                }
            }
            FormEvent::Press(key) => {
                if key.as_ref() == updates::CHECK {
                    self.pick_update(window, cx);
                }
                if let Some(name) = key.strip_prefix(permissions::PREFIX) {
                    self.open_permission(name.to_owned(), cx);
                }
            }
            FormEvent::Change { key, value } if docks::handles(key) => self.choose_dock(key, value, window, cx),
            FormEvent::Change { key, value } => {
                let lang = Theme::of(cx).lang;
                if self.intercept_confirm(key, value, window, cx) {
                    return;
                }
                if self.at == pages::MOTION {
                    self.stop_sample(window, cx);
                    if !motion::valid_points(key, value) {
                        let why = crate::row::say(("请填写四个坐标，x 在 0 到 1 之间，y 在 -0.3 到 1.3 之间", "Enter four coordinates with X from 0 to 1 and Y from -0.3 to 1.3."), lang);
                        self.say_problem(Word::NotSaved, &why, cx);
                        return;
                    }
                }
                let sections = self.topic_sections(lang);
                let field = sections.iter().flat_map(|section| &section.fields).find(|field| field.key == *key);
                let before = field.map(|field| (field.title.clone(), field.control.value()));
                let whole = self.before(key, before.as_ref().and_then(|(_, from)| from.clone()));
                let serial = self.changes;
                let is_kept = self.topic_change(key, value, window, cx);
                self.replay(window, cx);
                if is_kept && let Some((title, from)) = before
                    && from.as_ref() != Some(value)
                    && key.as_ref() != proxy::PASSWORD
                    && (!key.starts_with(proxy::PREFIX) || self.known.is_proxy_saved())
                {
                    let stage = if pages::is_tab(&self.at) && serial != self.changes { Stage::Writing(self.changes) } else { Stage::Saved };
                    self.remember_as(key.clone(), title, whole, stage, cx);
                }
            }
        }
    }

    pub(super) fn stop_replay(&mut self) {
        self.topics.replay = None;
    }

    fn replay(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.stop_replay();
        if self.at != pages::MOTION || self.stage.is_acting() || self.quiet_preview(cx) {
            return;
        }
        let open = self.side_shown() != app_shell_core::settings::Side::Open;
        let motion = Theme::of(cx).motion;
        let (_, shut, opened) = motion::timetable(self.known.island.motion, motion);
        self.topics.replay = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(motion.travel).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.quiet_preview(cx) {
                    this.stage_to(open, window, cx);
                }
            });
            cx.background_executor().timer(Duration::from_millis(if open { opened } else { shut }) + motion.slow).await;
            let _ = this.update_in(cx, |this, window, cx| this.turn_stage(window, cx));
        }));
    }

    pub(super) fn forget_topic(&mut self) {
        self.topics.done = None;
        self.topics.older.clear();
    }

    pub(super) fn forget_change(&mut self, key: &str) {
        let topics = &mut self.topics;
        if topics.done.as_ref().is_some_and(|done| done.key == key) {
            topics.done = topics.older.pop();
        } else if let Some(at) = topics.older.iter().rposition(|done| done.key == key) {
            topics.older.remove(at);
        } else {
            return;
        }
        self.undid(UndoOf::Topic);
    }

    pub(super) fn note_topic_typed(&mut self, event: &FormTyped) {
        let typed = &mut self.topics.typed;
        match &event.value {
            Some(value) => drop(typed.insert(event.key.clone(), value.clone())),
            None => drop(typed.remove(&event.key)),
        }
    }

    pub(super) fn take_topic_typed(&mut self) {
        for (key, value) in std::mem::take(&mut self.topics.typed) {
            self.known.draft.take(&key, &value);
        }
    }

    pub(super) fn forget_bar_topics(&mut self) {
        self.topics.older.retain(|done| !pages::is_on_bar(&done.key));
        self.topics.done.take_if(|done| pages::is_on_bar(&done.key));
    }

    pub(super) fn saved_up_to(&mut self, plugin: &str, serial: u64) {
        let topics = &mut self.topics;
        for done in topics.older.iter_mut().chain(&mut topics.done).filter(|done| done.is_of(plugin)) {
            if matches!(done.stage, Stage::Saving(at) if at <= serial) {
                done.stage = Stage::Saved;
            }
        }
    }

    pub(super) fn forget_unsaved(&mut self, plugin: &str) {
        let is_lost = |done: &mut Done| done.is_of(plugin) && matches!(done.stage, Stage::Saving(_) | Stage::Waiting);
        self.topics.older.extract_if(.., is_lost).for_each(drop);
        self.topics.done.take_if(is_lost);
    }

    pub(super) fn has_topic_note(&self) -> bool {
        self.topics.done.as_ref().is_some_and(|done| done.page == self.at)
    }

    pub(super) fn remember(&mut self, key: SharedString, title: SharedString, from: Option<Before>, cx: &mut Context<Self>) {
        self.remember_as(key, title, from, Stage::Saved, cx);
    }

    pub(super) fn remember_as(&mut self, key: SharedString, title: SharedString, from: Option<Before>, stage: Stage, cx: &mut Context<Self>) {
        if pages::is_on_bar(&key) {
            self.forget_bar_undo();
        }
        if let Some(prior) = self.topics.done.take().filter(|done| pages::is_same_place(&done.page, &self.at) && !done.undone && done.from.is_some()) {
            if self.topics.older.len() >= MOST {
                self.topics.older.remove(0);
            }
            self.topics.older.push(prior);
        }
        self.topics.done = Some(Done { page: self.at.clone(), key, title, from, gesture: None, dock: None, undone: false, stage });
        if self.has_topic_undo() || self.tab_writing() {
            self.can_undo(UndoOf::Topic);
        }
        cx.notify();
    }

    pub(super) fn topic_change(&mut self, key: &str, value: &Value, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if docks::handles(key) {
            self.choose_dock(key, value, window, cx);
            return false;
        }
        if gestures::handles(key) {
            return false;
        }
        let text = || if let Value::Text(text) = value { Some(text.to_string()) } else { None };
        if key == startup::KEY {
            return self.restore_login(value, window, cx);
        } else if key == super::general::SHOW {
            return self.restore_show(value, window, cx);
        } else if key == updates::CHANNEL {
            let beta = text().as_deref() == Some("beta");
            if let Some(news) = &mut Arc::make_mut(&mut self.known.facts).updates {
                news.beta = beta;
            }
            self.tell(move |source| source.take_beta_updates(beta).map(|()| None), window, cx);
        } else if key == deputy::KEY {
            self.choose_deputy(text().filter(|id| !id.is_empty()), window, cx);
        } else if let Some(agent) = key.strip_prefix(deputy::HOOKS) {
            let (Some(chosen), agent) = (text(), agent.to_owned()) else { return false };
            if let Some(hook) = Arc::make_mut(&mut self.known.facts).hooks.iter_mut().find(|hook| hook.agent == agent) {
                hook.taker = Some(chosen.clone());
            }
            self.tell(move |source| source.choose_hooks(&agent, &chosen).map(|()| None), window, cx);
        } else if let Some(public) = key.strip_prefix(phones::PREFIX) {
            let (Value::Flag(may), public) = (value.clone(), public.to_owned()) else { return false };
            if let Some(phone) = Arc::make_mut(&mut self.known.facts).phones.iter_mut().find(|phone| phone.public == public) {
                phone.may_allow = may;
            }
            self.tell(move |source| source.let_phone_allow(&public, may).map(|()| None), window, cx);
        } else if commands::parts(key).is_some() {
            let Some(keys) = text() else { return false };
            return self.set_keys(key, keys, window, cx);
        } else if key == proxy::PASSWORD {
            let Value::Text(text) = value else { return false };
            let password = Some(text.to_string()).filter(|text| !text.is_empty());
            let has_password = password.is_some();
            let lang = Theme::of(cx).lang;
            let title = crate::row::say(("密码", "Password"), lang);
            self.changes += 1;
            self.problem = None;
            self.save(
                move |source| source.set_proxy_password(password.as_deref()),
                move |this, result, window, cx| {
                    match result {
                        Ok(()) => {
                            Arc::make_mut(&mut this.known.facts).proxy_password = Some(has_password);
                            this.remember_as(proxy::PASSWORD.into(), title, None, Stage::Saved, cx);
                        }
                        Err(why) => this.say_problem(Word::NotSaved, &why, cx),
                    }
                    this.fill(window, cx);
                    this.panels.look_again(&this.known, cx);
                },
                window,
                cx,
            );
            return false;
        } else if key.starts_with(proxy::PREFIX) {
            let is_host = key == "proxy/host";
            match self.known.keep_proxy(key, value) {
                Ok(Some(write)) => {
                    self.topics.typed.clear();
                    self.tell(write, window, cx);
                }
                Ok(None) => {
                    let lang = Theme::of(cx).lang;
                    if is_host && self.known.draft.drops_credentials() {
                        self.problem = Some(super::changes::Problem {
                            what: crate::row::say(("链接里的账号和密码不会自动保存", "Credentials in the link are not saved automatically"), lang),
                            why: crate::row::say(("请在下方「用户名」和「密码」栏重新填写并确认", "Re-enter and confirm them in User name and Password below"), lang),
                            is_note: true,
                        });
                    } else {
                        self.problem = None;
                    }
                    self.fill(window, cx);
                    return false;
                }
                Err(why) => {
                    self.say_problem(Word::NotSaved, why.text(Theme::of(cx).lang), cx);
                    self.fill(window, cx);
                    return false;
                }
            }
        } else if let Some(write) = self.written(key, value) {
            self.tell(write, window, cx);
            if key.starts_with(desktop::PREFIX) {
                self.reload(cx);
            }
            if pages::is_on_bar(key) {
                self.idle_placed(window, cx);
            }
        } else {
            self.problem = None;
            self.fill(window, cx);
            return false;
        }
        true
    }

    pub(super) fn choose_deputy(&mut self, chosen: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let deputy = &mut Arc::make_mut(&mut self.known.facts).deputy;
        deputy.chosen.clone_from(&chosen);
        deputy.lapsed = None;
        self.tell(move |source| source.choose_deputy(chosen.as_deref()).map(|()| None), window, cx);
    }

    pub(super) fn pick_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::Stage;
        let version = match self.known.facts.updates.as_ref().map(|news| &news.stage) {
            Some(Stage::Idle) => None,
            Some(Stage::Ready(version) | Stage::Portable(version)) => Some(version.clone()),
            _ => return,
        };
        self.tell(move |source| {
            source.pick_update(version);
            Ok(None)
        }, window, cx);
        self.reload(cx);
    }

    fn open_permission(&mut self, name: String, cx: &mut Context<Self>) {
        self.problem = None;
        cx.notify();
        let source = std::sync::Arc::clone(&self.source);
        cx.spawn(async move |this, cx| {
            let opened = cx.background_spawn(async move { source.open_permission(&name) }).await;
            if let Err(why) = opened {
                let _ = this.update(cx, |this, cx| this.say_problem(Word::NotDone, &why, cx));
            }
        }).detach();
    }

    pub(super) fn undo_topic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_topic_undo() {
            return;
        }
        if self.undo_dock(window, cx) || self.undo_gesture(window, cx) {
            return;
        }
        let latest = self.topics.done.take().filter(|done| !done.undone);
        let Some(mut done) = latest.or_else(|| self.topics.older.pop()) else { return };
        let Some(from) = done.from.take() else { return };
        self.undid(UndoOf::Topic);
        let serial = self.changes;
        let undone = self.return_to(&done.key, from, window, cx);
        if undone {
            if pages::is_tab(&self.at) && serial != self.changes {
                done.stage = Stage::Writing(self.changes);
            } else if pages::plugin_of(&self.at).is_some() {
                if let Some(current) = &self.topics.done
                    && current.key == done.key
                    && matches!(current.stage, Stage::Saving(_) | Stage::Waiting)
                {
                    done.stage = current.stage;
                } else if self.plugin_edit.has_table_draft(&done.key) {
                    done.stage = Stage::Waiting;
                } else if serial != self.changes {
                    done.stage = Stage::Saving(self.changes);
                }
            }
            self.topics.done = Some(Done { undone: true, ..done });
        } else {
            self.topics.done = None;
            if self.problem.is_none() {
                self.say_problem(Word::UndoFailed, "", cx);
            }
        }
        cx.notify();
    }

    pub(super) fn has_topic_undo(&self) -> bool {
        if self.tab_writing() {
            return false;
        }
        if self.topics.done.as_ref().is_some_and(|done| matches!(done.stage, Stage::Saving(_))) {
            return false;
        }
        if self.at == old::WINGS && self.topics.docks.waiting() {
            return false;
        }
        if pages::is_tab(&self.at) && self.gesture_blocks_undo() {
            return false;
        }
        self.topics.done.as_ref().is_some_and(|done| pages::is_same_place(&done.page, &self.at) && if done.undone { !self.topics.older.is_empty() } else { done.from.is_some() })
    }

    pub(super) fn topic_failed(&self) -> bool {
        self.topics.done.as_ref().is_some_and(|done| done.stage == Stage::Missed && pages::is_same_place(&done.page, &self.at))
    }

    pub(super) fn topic_said(&self, lang: Lang) -> Option<SharedString> {
        let done = self.topics.done.as_ref().filter(|done| pages::is_same_place(&done.page, &self.at) && (self.problem.is_none() || done.stage == Stage::Missed))?;
        let word = if done.undone && !self.tab_writing() && !matches!(done.stage, Stage::Saving(_) | Stage::Waiting) { Word::UndoneSetting } else { done.stage.word() };
        Some(format!("{} · {}", done.title, word.text(lang)).into())
    }

    pub(super) fn topic_feedback(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if self.at == old::WINGS && let Some(feedback) = self.dock_feedback(theme) {
            return Some(feedback);
        }
        if self.at == pages::GESTURES && let Some(feedback) = self.gesture_feedback(theme) {
            return Some(feedback);
        }
        let lang = theme.lang;
        let message = self.topic_said(lang)?;
        let done = self.topics.done.as_ref()?;
        let this = cx.weak_entity();
        let undo = self.has_topic_undo().then(|| {
            let label = if done.undone { Word::UndoMore } else { Word::UndoSetting };
            Button::undo("undo-topic", label.shared(lang), self.undo_keys(UndoOf::Topic, cx)).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.undo_topic(window, cx));
            })
        });
        Some(said("topic-feedback", message, undo, theme))
    }

    pub(super) fn topic_empty(&self, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let (title, hint) = match self.at.as_ref() {
            PROVIDERS => (Word::NoHandlers, Some(crate::spec::text(lang, "装上支持 AI 审批代答、手机远控或审批钩子的插件后，会出现在这里", "Install plugins that support AI approval handling, phone remote approval, or approval hooks to manage them here"))),
            PERMISSIONS => (Word::NoPermissions, None),
            NETWORK => (Word::ReadFailed, None),
            _ => return div().into_any_element(),
        };
        let mut empty = Empty::new("nothing", EmptyKind::Nothing, title.shared(lang));
        if let Some(hint) = hint {
            empty = empty.hint(hint);
        }
        if self.at == PROVIDERS {
            let this = cx.weak_entity();
            empty = empty.action(Button::new("market", Word::BrowseMarket.shared(lang)).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.enter(old::MARKET.into(), window, cx));
            }));
        }
        div().pt(unit(40.0)).child(empty).into_any_element()
    }
}

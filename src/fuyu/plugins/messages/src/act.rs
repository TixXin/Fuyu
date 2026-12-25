use fuyu_contracts_island::{Open as Page, Settings, Stay};
use fuyu_contracts_messages::{Message, MessagesV1, Opened, Post, Source};
use fuyu_contracts_plugins::commands::CommandsV1;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env, Surface};
use fuyu_system_base::timer::{Wait};
use fuyu_system_desktop::apps::AppsV1;
use fuyu_system_input::clipboard::{Content, Write};
use fuyu_system_integration::notify::{Access};
use fuyu_system_integration::shell::{Open};

use crate::uses::{AppCalls, ClipboardCalls, CommandCalls, IslandCalls, NotifyCalls, ProcessCalls, ShellCalls, TimerCalls, WindowCalls};
use crate::book::{Item, Kind};
use crate::feed::{DAY_MS, threads};
use crate::notice::{self, Up};
use crate::open::{Outcome, Target, Ways};
use crate::serve::Told;
use crate::source::{MOST_PICKED, Picked, SOURCES, can_pick, spec};
use crate::{Act, MessagesPlugin, NEW, PAGE, SAID, UNREAD, code, now, offset};

const HOUR_MS: u64 = 3_600_000;
const MOST_POSTED: usize = 16;
const WINDOWS_SETTINGS: &str = "ms-settings:privacy-notifications";
const MAC_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

impl MessagesPlugin {
    pub(crate) fn take(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Filter(source) => {
                self.filter = source
                    .or_else(|| cx.value::<String>())
                    .filter(|source| !source.is_empty());
                self.chosen = None;
            }
            Act::Choose(source, id) => {
                self.see_thread(&source, &id);
                self.chosen = Some((source, id));
            }
            Act::Back => self.chosen = None,
            Act::Open(source, id) => self.open(source, id, cx),
            Act::Copy(source, id) => self.copy(&source, &id, cx),
            Act::CopyCode(source, id) => self.copy_code(&source, &id, cx),
            Act::Later(source, id) => self.put_off(source, id, cx),
            Act::See(source) => self.book.see(source.as_deref()),
            Act::SeeThread(source, id) => self.see_thread(&source, &id),
            Act::Drop(source, id) => self.drop_thread(&source, &id),
            Act::Clear(source) => self.book.clear(source.as_deref()),
            Act::Panel(open) => self.show_panel(open, cx),
            Act::Pick(id) => self.pick(&id, cx),
            Act::Ask => self.ask(cx),
            Act::Repair => self.repair(cx),
            Act::Repaired(found) => self.repaired(found, cx),
            Act::SystemSettings => self.system_settings(cx),
            Act::Settings => {
                let island = cx.service::<IslandCalls>();
                cx.send(async move {
                    island
                        .settings(Caller::default(), Settings::default())
                        .await
                });
            }
            Act::Show(source) => {
                self.panel = false;
                self.filter = source;
                self.chosen = None;
                let island = cx.service::<IslandCalls>();
                let page = PAGE.to_owned();
                cx.send(async move { island.open(Caller::default(), Page { page }).await });
            }
            Act::NoteGone => self.note = None,
            Act::OldRead(found) => self.old_read(found, cx),
            Act::Known(same) => self.told_of_run(same, cx),
            Act::Notices(told) => self.told_of_notices(told, cx),
            Act::Badges(told) => self.told_of_badges(told, cx),
            Act::BadgeGone(source) => self.badge_gone(&source, cx),
            Act::Flashed(window) => self.flashed(window, cx),
            Act::Flash(source, front) => self.flash(source, front, cx),
            Act::Front(app) => self.told_of_front(app, cx),
            Act::Locked(locked) => self.told_of_lock(locked, cx),
            Act::Asked(answer) => {
                self.asking = false;
                match answer {
                    Ok(allowed) => {
                        let windows = cx.system() == "windows";
                        self.access = Some(if windows {
                            allowed.others
                        } else {
                            allowed.badges
                        });
                        if self.access == Some(Access::Allowed) {
                            self.listen_again(cx);
                        }
                    }
                    Err(failure) => {
                        let key = if failure.code == "busy" {
                            "said.ask-busy"
                        } else {
                            "said.ask-failed"
                        };
                        self.say(cx.t(key).to_owned(), cx);
                    }
                }
            }
            Act::Senders(found) => self.senders = found.unwrap_or_default(),
            Act::Posted(plugin, post) => self.posted(&plugin, post, cx),
            Act::ProgramsChanged => self.programs.forget(),
            Act::PluginsChanged => {
                let commands = cx.service::<CommandCalls>();
                cx.run(
                    async move { commands.plugins(Caller::default(), ()).await },
                    Act::Installed,
                );
            }
            Act::Installed(found) => {
                let Ok(plugins) = found else { return };
                let is_on = |id: &str| plugins.iter().any(|plugin| plugin.on && plugin.id == id);
                self.posters.retain(|source, _| {
                    source
                        .rsplit_once('/')
                        .is_some_and(|(plugin, _)| is_on(plugin))
                });
                self.follow_sources(cx);
            }
            Act::Outcome(source, at_ms, outcome) => self.opened(&source, at_ms, outcome, cx),
            Act::Say(key) => self.say(cx.t(&key).to_owned(), cx),
            Act::Due(due) => self.bring_back(&due, cx),
            Act::Stayed => {
                if let Some(since) = self.staying_since.take()
                    && cx.now_ms() < since + HOUR_MS / 2
                {
                    self.staying_since = Some(since);
                }
            }
        }
    }

    pub(crate) fn settle(&mut self, cx: &mut Cx<Act>) {
        self.follow_front(cx);
        self.stay(cx);
        self.hold_island(cx);
        if self.plugins.is_none() && !self.posters.is_empty() {
            self.plugins = Some(cx.watch(CommandsV1::changed(), (), |()| Act::PluginsChanged));
        }
        if let Some(up) = &self.up
            && self
                .book
                .find(&up.source, &up.id)
                .is_none_or(|item| item.seen)
        {
            self.up = None;
            cx.hide_banner(NEW);
        }
        if self
            .chosen
            .as_ref()
            .is_some_and(|(source, id)| self.book.find(source, id).is_none())
        {
            self.chosen = None;
        }
        self.settle_bar(cx);
        let told = self.tells(cx);
        if self.shared.set(told) {
            cx.publish(MessagesV1::changed(), &());
        }
    }

    fn stay(&mut self, cx: &mut Cx<Act>) {
        if self.staying_since.is_some() || self.book.is_empty() {
            return;
        }
        self.staying_since = Some(cx.now_ms());
        let timer = cx.service::<TimerCalls>();
        cx.run(
            async move {
                timer
                    .wait(Caller::default(), Wait { millis: HOUR_MS })
                    .await
            },
            |_| Act::Stayed,
        );
    }

    fn hold_island(&mut self, cx: &mut Cx<Act>) {
        let on = self.book.all_unread().any() && cx.setting("autoTuckHoldMessages");
        if std::mem::replace(&mut self.holding, on) != on {
            let island = cx.service::<IslandCalls>();
            cx.send(async move { island.stay(Caller::default(), Stay { on }).await });
        }
    }

    fn settle_bar(&mut self, cx: &mut Cx<Act>) {
        let unread = self.book.all_unread();
        let bar = (unread.any() && cx.setting("showInBar")).then(|| notice::trail(unread, cx));
        if bar == self.bar {
            return;
        }
        match &bar {
            Some(trail) => cx.trail(UNREAD, trail),
            None => cx.hide_trail(UNREAD),
        }
        self.bar = bar;
    }

    fn message(&self, item: &Item, env: &Env) -> Message {
        let words = |text: &str| {
            if self.hides_words() {
                String::new()
            } else {
                text.to_owned()
            }
        };
        let title = notice::title(item, env);
        Message {
            id: item.id.clone(),
            source: item.source.clone(),
            title: if item.kind == Kind::Words {
                words(&title)
            } else {
                title
            },
            body: words(&item.body),
            at_ms: item.at_ms,
            seen: item.seen,
            code: item
                .code
                .clone()
                .filter(|_| !self.hides_words() && env.setting("otpCopy")),
        }
    }

    fn tells(&self, env: &Env) -> Told {
        let on = self.sources_on(env);
        let off = SOURCES
            .iter()
            .map(|spec| spec.id.to_owned())
            .filter(|id| !on.contains(id));
        let off: Vec<String> = off
            .filter(|id| id != "tim" || env.system() == "windows")
            .collect();
        let source = |id: &String| {
            let unread = self.book.unread(id);
            Source {
                id: id.clone(),
                name: self.name(id, env),
                on: on.contains(id),
                unread: unread.count,
                pending: unread.pending,
                latest_ms: self.book.of(id).first().map(|item| item.at_ms),
            }
        };
        let sources = on.iter().chain(&off).map(source).collect();
        let messages = self
            .book
            .newest_first(None)
            .into_iter()
            .map(|item| self.message(item, env))
            .collect();
        Told { sources, messages }
    }

    pub(crate) fn tell(&mut self, fresh: Vec<(String, String)>, cx: &mut Cx<Act>) {
        let mut items: Vec<Item> = fresh
            .iter()
            .filter_map(|(source, id)| self.book.find(source, id))
            .cloned()
            .collect();
        items.sort_by_key(|item| item.at_ms);
        let Some(newest) = items.last() else { return };
        let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
        let day = (now(cx) + offset(cx)).div_euclid(DAY_MS);
        if self.today.day != day {
            self.today.day = day;
            self.today.count = 0;
        }
        self.today.count += count;
        self.today.last_ms = newest.at_ms;
        self.today.last_source = self.name(&newest.source, cx);
        for item in &items {
            cx.publish(MessagesV1::arrived(), &self.message(item, cx));
        }
        self.raise(&items, cx);
    }

    pub(crate) fn raise(&mut self, items: &[Item], cx: &mut Cx<Act>) {
        let Some(newest) = items.last() else { return };
        let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
        let more = self.up.as_ref().map_or(count - 1, |up| up.more + count);
        let name = self.name(&newest.source, cx);
        let banner = if self.hides_words() {
            for item in items {
                *self.missed.entry(item.source.clone()).or_default() += 1;
            }
            notice::locked(
                &name,
                self.missed.get(&newest.source).copied().unwrap_or(1),
                cx,
            )
        } else {
            notice::banner(newest, &name, more, cx)
        };
        self.up = Some(Up {
            source: newest.source.clone(),
            id: newest.id.clone(),
            more,
        });
        cx.banner(NEW, &banner);
    }

    fn hides_words(&self) -> bool {
        self.locked || !self.lock_known
    }

    fn told_of_lock(&mut self, locked: bool, cx: &mut Cx<Act>) {
        let first = !std::mem::replace(&mut self.lock_known, true);
        if self.locked == locked {
            if first {
                self.missed.clear();
            }
            return;
        }
        self.locked = locked;
        self.missed.clear();
        if self.up.take().is_some() {
            cx.hide_banner(NEW);
        }
    }

    pub(crate) fn say(&mut self, words: String, cx: &mut Cx<Act>) {
        if cx.is_visible(&Surface::page(PAGE)) {
            self.note = Some((cx.now_ms(), words));
        } else {
            cx.banner(SAID, &notice::said(&words));
        }
    }

    fn thread_ids(&self, source: &str, id: &str) -> Vec<String> {
        let threads = threads(&self.book, Some(source));
        let found = threads.iter().find(|thread| thread.has(source, id));
        found
            .map(|thread| thread.items.iter().map(|item| item.id.clone()).collect())
            .unwrap_or_default()
    }

    fn see_thread(&mut self, source: &str, id: &str) {
        for id in self.thread_ids(source, id) {
            self.book.see_one(source, &id);
        }
    }

    fn drop_thread(&mut self, source: &str, id: &str) {
        let ids = self.thread_ids(source, id);
        self.book.remove(source, |item| !ids.contains(&item.id));
    }

    fn open(&mut self, source: String, id: String, cx: &mut Cx<Act>) {
        let handed = self.book.find(&source, &id).is_some_and(|item| item.handed)
            || self.posters.contains_key(&source);
        if handed {
            self.book.see_one(&source, &id);
            return cx.publish(MessagesV1::opened(), &Opened { source, id });
        }
        let picked = self.picked.iter().find(|picked| picked.source() == source);
        let mac = cx.system() == "macos";
        let target = spec(&source)
            .map(|spec| Target::of_spec(spec, mac))
            .or_else(|| picked.map(Target::of_picked));
        let Some(target) = target else { return };
        if self.installs.is_none() {
            let changed = cx.watch(AppsV1::changed(), (), |()| Act::ProgramsChanged);
            self.installs = Some(changed);
        }
        let ways = Ways {
            programs: self.programs.clone(),
            windows: cx.service::<WindowCalls>(),
            apps: cx.service::<AppCalls>(),
            process: cx.service::<ProcessCalls>(),
            shell: cx.service::<ShellCalls>(),
        };
        let at = now(cx);
        cx.run(target.open(ways), move |outcome| {
            Act::Outcome(source, at, outcome)
        });
    }

    fn opened(&mut self, source: &str, at_ms: i64, outcome: Outcome, cx: &mut Cx<Act>) {
        let key = match outcome {
            Outcome::Opened => {
                self.flashes.forget(source);
                if cx.setting("autoClear") {
                    self.book.looked_at(source, at_ms);
                } else {
                    self.book.see(Some(source));
                }
                return;
            }
            Outcome::InTray => "said.in-tray",
            Outcome::NotFound => "said.not-found",
        };
        let words = cx.tf(key, &[("source", &self.name(source, cx))]);
        self.say(words, cx);
    }

    fn write(&self, write: Write, cx: &mut Cx<Act>) {
        let clipboard = cx.service::<ClipboardCalls>();
        cx.run(
            async move { clipboard.write(Caller::default(), write).await },
            |done| {
                Act::Say(
                    if done.is_ok() {
                        "said.copied"
                    } else {
                        "said.copy-failed"
                    }
                    .to_owned(),
                )
            },
        );
    }

    fn copy(&mut self, source: &str, id: &str, cx: &mut Cx<Act>) {
        let Some(item) = self.book.find(source, id) else {
            return;
        };
        let text = if item.body.trim().is_empty() {
            notice::title(item, cx)
        } else {
            item.body.trim().to_owned()
        };
        self.write(
            Write {
                content: Content::text(text),
                unrecorded: false,
            },
            cx,
        );
    }

    fn copy_code(&mut self, source: &str, id: &str, cx: &mut Cx<Act>) {
        let Some(code) = self
            .book
            .find(source, id)
            .and_then(|item| item.code.clone())
        else {
            return;
        };
        self.write(
            Write {
                content: Content::text(code),
                unrecorded: true,
            },
            cx,
        );
        self.book.see_one(source, id);
    }

    fn show_panel(&mut self, open: bool, cx: &mut Cx<Act>) {
        self.panel = open;
        if open && cx.system() == "windows" {
            let notify = cx.service::<NotifyCalls>();
            cx.run(
                async move { notify.senders(Caller::default(), ()).await },
                Act::Senders,
            );
        }
    }

    fn pick(&mut self, id: &str, cx: &mut Cx<Act>) {
        let known = self.picked.iter().position(|picked| picked.is(id));
        let wanted = cx.value::<bool>().unwrap_or(known.is_none());
        match known {
            Some(at) if !wanted => drop(self.picked.remove(at)),
            None if wanted && self.picked.len() < MOST_PICKED => {
                let sender = self
                    .senders
                    .iter()
                    .find(|sender| sender.id == id && can_pick(sender));
                self.picked.extend(sender.map(|sender| Picked {
                    id: sender.id.clone(),
                    name: sender.name.clone(),
                }));
            }
            _ => return,
        }
        self.follow_sources(cx);
    }

    fn ask(&mut self, cx: &mut Cx<Act>) {
        if std::mem::replace(&mut self.asking, true) {
            return;
        }
        let notify = cx.service::<NotifyCalls>();
        cx.run(
            async move { notify.ask(Caller::default(), ()).await },
            Act::Asked,
        );
    }

    fn system_settings(&self, cx: &mut Cx<Act>) {
        let target = if cx.system() == "windows" {
            WINDOWS_SETTINGS
        } else {
            MAC_SETTINGS
        }
        .to_owned();
        let shell = cx.service::<ShellCalls>();
        cx.send(async move { shell.open(Caller::default(), Open { target }).await });
    }

    fn posted(&mut self, plugin: &str, post: Post, cx: &mut Cx<Act>) {
        let source = format!("{plugin}/{}", post.source);
        let is_new = !self.posters.contains_key(&source);
        let mine = self.posters.keys().filter(|known| {
            known
                .rsplit_once('/')
                .is_some_and(|(owner, _)| owner == plugin)
        });
        if is_new && mine.count() >= MOST_POSTED {
            return eprintln!("{plugin} has too many message sources");
        }
        self.posters.insert(
            source.clone(),
            if post.name.is_empty() {
                post.source
            } else {
                post.name
            },
        );
        if is_new {
            cx.post(Act::PluginsChanged);
        }
        let at = now(cx);
        let title = if post.title.is_empty() {
            self.name(&source, cx)
        } else {
            post.title
        };
        let fresh = self.book.put(Item {
            code: code::find(&title, &post.body),
            id: post.id.clone(),
            source: source.clone(),
            title,
            body: post.body,
            at_ms: if post.at_ms > 0 {
                post.at_ms.min(at)
            } else {
                at
            },
            seen: post.quiet,
            kind: Kind::Words,
            mark: None,
            handed: true,
        });
        if fresh && !post.quiet {
            self.tell(vec![(source, post.id)], cx);
        }
    }
}

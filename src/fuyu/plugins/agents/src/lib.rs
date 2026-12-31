mod approvals;
pub mod book;
pub mod cards;
pub mod control;
mod front;
mod nest;
mod joined;
pub mod jump;
pub mod page;
mod rule;
pub mod rules;
mod search;
mod serve;
mod services;
mod vouch;
pub mod widget;

use std::collections::BTreeSet;
use std::sync::Arc;

use fuyu_contracts_agents::{
    Session,
    agents::{AgentsV1, Key},
    approvals::{Approval, ApprovalsV1, Decide},
    control::{Can, ControlV1, Outcome},
    harness::{About, Answered, HarnessV1},
    jump::{Landed, TerminalsV1},
    transcript::{Page, TranscriptV1},
};
use fuyu_contracts_plugins::commands::Plugin as Installed;
use fuyu_contracts_search::source::Run;
use fuyu_plugin::api::{BoxFuture, Caller, SettingsOptions, SettingsQuery, SmallMap};
use fuyu_plugin::{Closed, Cx, Env, Failure, Node, Plugin, Point, Row, SettingsContext, Surface, Texts};
use fuyu_libs_agents::RecordsV1;
use fuyu_system_machine::process::{Follow, Said};
use serde::{Deserialize, Serialize};

use crate::book::Book;
use crate::cards::{CardAct, Deck};
use crate::joined::{Joined, JoinedAct};
use crate::page::Screen;
use crate::search::Index;
use crate::serve::{Server, Shared, lock};
use crate::services::{CommandsV1, ProcessV1, RelayV1, SearchSourceV1};

pub use crate::page::LIST;
pub use crate::search::{SOURCE, label};

pub const PLUGIN_ID: &str = "@fuyu/agents";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Agents {
    pub book: Book,
    pub page: page::Store,
    carried: bool,
    #[serde(skip)]
    deck: Deck,
    #[serde(skip)]
    joined: Vec<Joined>,
    #[serde(skip)]
    parts: Vec<Installed>,
    #[serde(skip)]
    shared: Shared,
    #[serde(skip)]
    sent: Option<Vec<Session>>,
    #[serde(skip)]
    index: Index,
    #[serde(skip)]
    screen: Screen,
    #[serde(skip)]
    ending: SmallMap<Key, (fuyu_plugin::Watch, String)>,
    #[serde(skip)]
    unsent: SmallMap<Key, String>,
    #[serde(skip)]
    watching: Option<fuyu_plugin::Watch>,
    #[serde(skip)]
    front: Option<(u64, String)>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Page(page::PageAct),
    #[serde(skip)]
    PageBg(page::BgAct),
    Card(CardAct),
    Joined(JoinedAct),
    #[serde(skip)]
    Pressed(Decide, Option<String>),
    #[serde(skip)]
    InWindow(String, Option<u64>),
    #[serde(skip)]
    CardAnswered(Answered),
    #[serde(skip)]
    ByPhone(String, String),
    #[serde(skip)]
    About(String, About),
    #[serde(skip)]
    Carried(Option<Option<bool>>),
    Archive(Key),
    Restore(Key),
    Pin(Key, bool),
    Open(Key),
    Close,
    Archived(bool),
    Older(u64),
    Draft,
    Send,
    Stop,
    Jump(Key),
    OpenPage,
    #[serde(skip)]
    Cards(String, Vec<Approval>),
    #[serde(skip)]
    Ask(Decide),
    #[serde(skip)]
    Wake,
    #[serde(skip)]
    Read(Key, u64, Page),
    #[serde(skip)]
    Could(Key, Can),
    #[serde(skip)]
    Sent(Key, Outcome),
    #[serde(skip)]
    Stopped(Key, Outcome),
    #[serde(skip)]
    Jumped(Key, Result<Landed, Failure>),
    #[serde(skip)]
    Resume(Key, Follow, String),
    #[serde(skip)]
    Resumed(Key, Option<i32>),
    #[serde(skip)]
    Stopping(Key),
    #[serde(skip)]
    Front(Option<(u64, String)>),
    #[serde(skip)]
    InFront(Vec<Key>, Vec<String>),
    #[serde(skip)]
    Going(Vec<(Key, Option<Follow>)>),
    #[serde(skip)]
    Put(String, Vec<Session>),
    #[serde(skip)]
    Seen(Key),
    #[serde(skip)]
    SeenBy(String, Vec<Key>),
    #[serde(skip)]
    PluginsChanged,
    #[serde(skip)]
    Plugins(u64, Vec<Installed>),
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Holders,
    #[serde(skip)]
    Vouched(Vec<(String, String)>),
    #[serde(skip)]
    Run(Run),
    #[serde(skip)]
    Landed(u64, Result<Landed, Failure>),
    #[serde(skip)]
    Indexed(Result<(), Failure>),
}

impl Agents {
    fn find_resumed(&mut self, cx: &mut Cx<Act>) {
        if let Some(server) = self.screen.server.clone() {
            cx.run(async move { server.tidy_resumed().await }, Act::Going);
        }
    }

    fn await_end(&mut self, key: Key, follow: Follow, words: String, cx: &mut Cx<Act>) {
        let ended = key.clone();
        let watch = cx.watch_some(ProcessV1::said(), follow, move |said: Said| said.ended.map(|how| Act::Resumed(ended.clone(), how.code)));
        if let Some((old, _)) = self.ending.insert(key, (watch, words)) {
            cx.unwatch(old);
        }
    }

    fn let_end(&mut self, key: &Key, cx: &mut Cx<Act>) -> Option<String> {
        let (watch, words) = self.ending.remove(key)?;
        cx.unwatch(watch);
        Some(words)
    }

    fn refresh(&mut self, cx: &mut Cx<Act>) {
        let mut known = self.book.known(&self.effective_rules(cx), cx.now_ms());
        for session in &mut known {
            session.agent_name = self.agent_name(&session.agent);
        }
        if self.sent.as_ref() != Some(&known) {
            lock(&self.shared).known.clone_from(&known);
            cx.publish(AgentsV1::sessions(), &known);
            self.sent = Some(known);
            self.place_bar(cx);
            self.watch_front(cx);
        }
        self.index(cx);
        self.follow(cx);
    }

    pub(crate) fn known(&self) -> &[Session] {
        self.sent.as_deref().unwrap_or_default()
    }

    fn ask_plugins(&self, cx: &mut Cx<Act>) {
        let asked = self.book.asking();
        let commands = cx.service::<CommandsV1>();
        cx.run(
            async move { commands.plugins(Caller::default(), ()).await },
            move |found| Act::Plugins(asked, found.unwrap_or_default()),
        );
    }
}

impl Plugin for Agents {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.point {
            Point::Settings => self.joined_settings(env),
            Point::Widget => widget::widget(self, env.frame().height, env),
            _ => self.view_page(env),
        }
    }

    fn banner_closed(&mut self, id: &str, why: Closed, cx: &mut Cx<Act>) {
        self.card_banner_closed(id, &why, cx);
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        self.view_rows(list, from, to, env)
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point == Point::IslandPage {
            self.page_visible(visible, cx);
        }
        if visible {
            self.check_joined(cx);
        }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.book.start(cx.now_ms());
        let server = Arc::new(Server {
            shared: self.shared.clone(),
            terminals: cx.service::<TerminalsV1>(),
            relay: cx.service::<RelayV1>(),
            process: cx.service::<ProcessV1>(),
            fs: cx.service::<RecordsV1>(),
            handle: cx.handle(),
        });
        cx.provide::<HarnessV1>(server.clone());
        cx.provide::<AgentsV1>(server.clone());
        cx.provide::<ControlV1>(server.clone());
        cx.provide::<TranscriptV1>(server.clone());
        cx.provide::<ApprovalsV1>(server.clone());
        self.screen.server = Some(server);
        cx.watch(RelayV1::holders(), (), |()| Act::Holders);
        cx.watch(CommandsV1::changed(), (), |()| Act::PluginsChanged);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::Wanted);
        cx.watch(SearchSourceV1::run(), (), Act::Run);
        self.carry_rule(cx);
        self.ask_plugins(cx);
        self.recheck(cx);
        self.refresh(cx);
        self.find_resumed(cx);
    }

    fn command(&mut self, id: &str, cx: &mut Cx<Act>) {
        self.run_command(id, cx);
    }

    fn settings_options(
        &self,
        query: SettingsQuery,
        cx: SettingsContext<'_, Act>,
    ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
        let hidden = cx.settings().get("hiddenAgents").and_then(|set| set.as_array()).cloned().unwrap_or_default();
        let items = self.agent_options(hidden.iter().filter_map(|one| one.as_str()));
        Box::pin(std::future::ready(Ok(SettingsOptions { key: query.key, items })))
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.tell_rules(cx);
        self.refresh(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Page(act) => self.page_act(act, cx),
            Act::PageBg(act) => self.page_bg(act, cx),
            Act::Archive(key) => {
                self.book.archive(&key);
                self.refresh(cx);
            }
            Act::Restore(key) => {
                self.book.restore(&key);
                self.refresh(cx);
            }
            Act::Pin(key, on) => {
                self.book.pin(&key, on);
                self.refresh(cx);
            }
            Act::Open(key) => self.show(key, cx),
            Act::Close => self.close(),
            Act::Archived(archived) => self.show_archived(archived),
            Act::Older(before) => self.older(before, cx),
            Act::Draft => self.draft(cx),
            Act::Send => self.send(cx),
            Act::Stop => self.stop(cx),
            Act::Jump(key) => self.jump_to(key, cx),
            Act::OpenPage => widget::open_page(cx),
            Act::Read(key, before, page) => self.got_page(&key, before, page),
            Act::Cards(plugin, cards) => {
                self.deck.put(&plugin, &cards);
                self.cards(plugin, cards, cx);
                self.show_cards(cx);
            }
            Act::Card(act) => self.card_act(act, cx),
            Act::Joined(act) => self.joined_act(act, cx),
            Act::Pressed(decide, failure) => self.pressed(&decide, failure, cx),
            Act::InWindow(card, window) => self.in_window(&card, window, cx),
            Act::CardAnswered(answered) => self.card_answered(&answered.id, answered.failure, cx),
            Act::ByPhone(phone, tool) => self.said_by_phone(&phone, &tool, cx),
            Act::About(plugin, about) => self.described(plugin, about, cx),
            Act::Carried(on) => self.rule_carried(on, cx),
            Act::Ask(decide) => self.ask_holder(decide, cx),
            Act::Wake => {}
            Act::Could(key, can) => self.could(&key, can),
            Act::Sent(key, outcome) => self.sent(&key, outcome, cx),
            Act::Stopped(key, outcome) => self.stopped(&key, outcome, cx),
            Act::Jumped(key, landed) => self.jumped(key, landed, cx),
            Act::Front(window) => self.front_changed(window, cx),
            Act::InFront(asked, front) => self.in_front(asked, front, cx),
            Act::Resume(key, follow, words) => self.await_end(key, follow, words, cx),
            Act::Resumed(key, code) => {
                if let Some(words) = self.let_end(&key, cx).filter(|_| code != Some(0)) {
                    self.unsent.insert(key, words);
                    self.not_sent(cx);
                }
                self.ask_can(cx);
                self.find_resumed(cx);
            }
            Act::Stopping(key) => {
                self.let_end(&key, cx);
            }
            Act::Going(found) => {
                for (key, follow) in found {
                    match follow {
                        Some(follow) if self.ending.get(&key).is_none() => self.await_end(key, follow, String::new(), cx),
                        Some(_) => {}
                        None => {
                            self.ending.remove(&key);
                            self.unsent.insert(key, String::new());
                            self.not_sent(cx);
                        }
                    }
                }
            }
            Act::Put(plugin, sessions) => {
                self.book.put(&plugin, sessions);
                self.refresh(cx);
            }
            Act::Seen(key) => {
                self.book.see(&key);
                self.refresh(cx);
            }
            Act::SeenBy(plugin, keys) => {
                for key in keys {
                    self.book.see_from(&plugin, &key);
                }
                self.refresh(cx);
            }
            Act::PluginsChanged => self.ask_plugins(cx),
            Act::Plugins(asked, plugins) if !plugins.is_empty() => {
                self.installed(&plugins);
                let on: BTreeSet<String> = plugins
                    .into_iter()
                    .filter(|plugin| plugin.on)
                    .map(|plugin| plugin.id)
                    .collect();
                self.deck.keep_plugins(|plugin| on.contains(plugin));
                self.show_cards(cx);
                if self.book.keep_only(&on, asked) {
                    cx.publish(HarnessV1::wanted(), &());
                }
                self.refresh(cx);
            }
            Act::Plugins(..) => {}
            Act::Wanted => self.reindex(cx),
            Act::Holders => self.holders_changed(cx),
            Act::Vouched(refused) => self.vouched(&refused, cx),
            Act::Run(run) if run.is_for(PLUGIN_ID, SOURCE) => self.picked(&run, cx),
            Act::Run(_) => {}
            Act::Landed(run, landed) => Self::landed(run, landed, cx),
            Act::Indexed(result) => self.indexed(result, cx),
        }
    }
}

fuyu_plugin::export!(Agents);

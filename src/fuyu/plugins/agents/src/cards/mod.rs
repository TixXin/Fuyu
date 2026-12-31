mod detail;
mod links;
mod view;

use fuyu_contracts_agents::{
    agents::Key,
    approvals::{Approval, Decide, Verdict, code},
    harness::HarnessV1,
    jump::TerminalsV1,
};
use fuyu_libs_agents::text::tool_text;
use fuyu_plugin::{Closed, Cx, Env, Node, api::Caller, sort_few, view::Tone};
use fuyu_system_relay::{Shown, code as relay};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Act, Agents, jump, services::RelayV1};

const SLOTS: [&str; 2] = ["approval", "approval-next"];
const SENDING_MS: u64 = 12_000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picked {
    pub options: Vec<usize>,
    pub typed: String,
}

#[derive(Debug, Clone)]
pub struct Card {
    pub plugin: String,
    pub asked: Approval,
    pub input: Value,
    pub picked: Vec<Picked>,
    pub feedback: String,
    pub trouble: String,
    sent_ms: Option<u64>,
}

#[derive(Default)]
pub struct Deck {
    pub cards: Vec<Card>,
    banner: Option<String>,
    showing: String,
    slot: usize,
    sought: String,
    window: u64,
}

#[derive(Serialize, Deserialize)]
pub enum CardAct {
    Decide { id: String, verdict: Verdict },
    Pick { id: String, question: usize, option: usize },
    Type { id: String, question: usize },
    Feedback { id: String },
}

fn needs_press(verdict: Verdict) -> bool {
    !matches!(verdict, Verdict::Deny | Verdict::HandBack)
}

impl Card {
    fn new(plugin: String, asked: Approval) -> Self {
        let input = serde_json::from_str(&asked.input).unwrap_or_else(|_| Value::String(asked.input.clone()));
        let picked = vec![Picked::default(); asked.questions.len()];
        Self { plugin, asked, input, picked, feedback: String::new(), trouble: String::new(), sent_ms: None }
    }

    pub fn key(&self) -> Key {
        Key::new(self.asked.agent.clone(), self.asked.session.clone())
    }

    pub fn text(&self) -> String {
        tool_text(&self.asked.tool, &self.input)
    }

    pub fn is_sending(&self, now: u64) -> bool {
        self.sent_ms.is_some_and(|at| now.saturating_sub(at) < SENDING_MS)
    }

    pub fn seal(&self, verdict: Verdict) -> String {
        if verdict == Verdict::HandBack { String::new() } else { self.shown().seal() }
    }

    fn shown(&self) -> Shown {
        Shown::new(self.asked.id.clone(), self.asked.digest.clone())
    }

    pub fn answer(&self, at: usize) -> Option<String> {
        let (question, picked) = (self.asked.questions.get(at)?, self.picked.get(at)?);
        let typed = picked.typed.trim();
        if !typed.is_empty() {
            return Some(typed.to_owned());
        }
        let labels: Vec<&str> =
            picked.options.iter().filter_map(|at| question.options.get(*at)).map(|one| one.label.as_str()).collect();
        (!labels.is_empty()).then(|| labels.join(", "))
    }

    pub fn answers_at_once(&self, question: usize) -> bool {
        self.asked.questions.len() == 1 && self.asked.questions.get(question).is_some_and(|one| !one.multi)
    }

    fn pick(&mut self, question: usize, option: usize) -> bool {
        let at_once = self.answers_at_once(question);
        let multi = self.asked.questions.get(question).is_some_and(|one| one.multi);
        let Some(picked) = self.picked.get_mut(question) else { return false };
        picked.typed.clear();
        if !multi {
            picked.options = vec![option];
        } else if let Some(at) = picked.options.iter().position(|one| *one == option) {
            picked.options.remove(at);
        } else {
            picked.options.push(option);
            sort_few(&mut picked.options, Ord::cmp);
        }
        at_once
    }

    fn decision(&self, verdict: Verdict) -> Option<Decide> {
        let decide = Decide::new(self.asked.id.clone(), self.asked.digest.clone(), verdict)
            .with_message(self.feedback.trim().to_owned());
        if verdict != Verdict::Answers {
            return Some(decide);
        }
        let answer = |(at, one): (usize, &fuyu_contracts_agents::approvals::Question)| Some((one.question.clone(), self.answer(at)?));
        let answers: Option<_> = self.asked.questions.iter().enumerate().map(answer).collect();
        Some(decide.with_answers(answers?))
    }
}

impl Deck {
    fn card(&mut self, id: &str) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.asked.id == id)
    }

    fn take(&mut self, id: &str) -> Option<Card> {
        let at = self.cards.iter().position(|card| card.asked.id == id)?;
        Some(self.cards.remove(at))
    }

    pub fn keep_plugins(&mut self, on: impl Fn(&str) -> bool) {
        self.cards.retain(|card| on(&card.plugin));
    }

    pub fn put(&mut self, plugin: &str, asked: &[Approval]) {
        let mine = |card: &Card| card.plugin == plugin;
        self.cards.retain(|card| !mine(card) || asked.contains(&card.asked));
        for one in asked.iter().filter(|one| !one.own_card) {
            if !self.cards.iter().any(|card| mine(card) && card.asked.id == one.id) {
                self.cards.push(Card::new(plugin.to_owned(), one.clone()));
            }
        }
        sort_few(&mut self.cards, |a, b| (a.asked.at_ms, &a.asked.id).cmp(&(b.asked.at_ms, &b.asked.id)));
    }
}

impl Agents {
    pub(crate) fn card_nodes(&self, env: &Env) -> Vec<Node> {
        view::page(&self.deck, env, &|agent| self.agent_name(agent))
    }

    pub(crate) fn show_cards(&mut self, cx: &mut Cx<Act>) {
        self.seek_window(cx);
        let next = view::banner(&self.deck, cx, &|agent| self.agent_name(agent));
        let next = next.map(|(card, banner)| (card, banner.with_window(self.deck.window)));
        let deck = &mut self.deck;
        let Some((card, banner)) = next else {
            if deck.banner.take().is_some() {
                cx.hide_banner(SLOTS[deck.slot]);
            }
            return;
        };
        if card != deck.showing {
            if !deck.showing.is_empty() {
                if deck.banner.take().is_some() {
                    cx.hide_banner(SLOTS[deck.slot]);
                }
                deck.slot = 1 - deck.slot;
            }
            deck.showing = card;
        }
        let drawn = serde_json::to_string(&banner).unwrap_or_default();
        if deck.banner.as_ref() != Some(&drawn) {
            cx.banner(SLOTS[deck.slot], &banner);
            deck.banner = Some(drawn);
        }
    }

    fn seek_window(&mut self, cx: &mut Cx<Act>) {
        let first = self.deck.cards.first().map(|card| (card.asked.id.clone(), card.key()));
        let (id, key) = first.unzip();
        let id = id.unwrap_or_default();
        if id == self.deck.sought {
            return;
        }
        (self.deck.window, self.deck.sought) = (0, id.clone());
        let Some(goto) = key.and_then(|key| self.session_of(&key).map(jump::goto)) else { return };
        let terminals = cx.service::<TerminalsV1>();
        cx.run(
            async move { terminals.window(Caller::default(), goto).await.ok().flatten() },
            move |window| Act::InWindow(id, window),
        );
    }

    pub(crate) fn in_window(&mut self, card: &str, window: Option<u64>, cx: &mut Cx<Act>) {
        if self.deck.sought == card && let Some(window) = window {
            self.deck.window = window;
            self.show_cards(cx);
        }
    }

    pub(crate) fn card_banner_closed(&mut self, id: &str, why: &Closed, cx: &mut Cx<Act>) {
        if matches!(why, Closed::Dismissed | Closed::HandedBack) && self.deck.banner.is_some() && id == SLOTS[self.deck.slot] {
            self.deck.banner = None;
            let showing = self.deck.showing.clone();
            if let Some(card) = self.deck.take(&showing)
                && let Some(decide) = card.decision(Verdict::HandBack)
            {
                cx.publish(HarnessV1::decide(), &decide);
            }
            self.show_cards(cx);
        }
    }

    pub(crate) fn card_act(&mut self, act: CardAct, cx: &mut Cx<Act>) {
        match act {
            CardAct::Decide { id, verdict } => self.decide_card(&id, verdict, cx),
            CardAct::Pick { id, question, option } => {
                if self.deck.card(&id).is_some_and(|card| card.pick(question, option)) {
                    self.decide_card(&id, Verdict::Answers, cx);
                }
            }
            CardAct::Type { id, question } => {
                let typed: String = cx.value().unwrap_or_default();
                if let Some(picked) = self.deck.card(&id).and_then(|card| card.picked.get_mut(question)) {
                    picked.typed = typed;
                }
            }
            CardAct::Feedback { id } => {
                let feedback: String = cx.value().unwrap_or_default();
                if let Some(card) = self.deck.card(&id) {
                    card.feedback = feedback;
                }
            }
        }
        self.show_cards(cx);
    }

    fn decide_card(&mut self, id: &str, verdict: Verdict, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let Some(card) = self.deck.card(id).filter(|card| !card.is_sending(now)) else { return };
        let Some(decide) = card.decision(verdict) else { return };
        card.sent_ms = Some(now);
        card.trouble.clear();
        let (key, shown) = (card.key(), card.shown());
        self.book.see(&key);
        if verdict != Verdict::HandBack {
            let relay = cx.service::<RelayV1>();
            cx.run(async move { relay.by_press(Caller::default(), shown).await }, move |done| {
                Act::Pressed(decide, done.err().map(|failure| failure.code))
            });
            return;
        }
        cx.publish(HarnessV1::decide(), &decide);
        if self.session_of(&key).is_some() {
            self.jump_after_handing_back(key, cx);
        }
    }

    pub(crate) fn pressed(&mut self, decide: &Decide, failure: Option<String>, cx: &mut Cx<Act>) {
        match failure {
            None => cx.publish(HarnessV1::decide(), decide),
            Some(_) if !needs_press(decide.verdict) => cx.publish(HarnessV1::decide(), decide),
            Some(why) => self.card_answered(&decide.id, Some(why), cx),
        }
    }

    pub(crate) fn card_answered(&mut self, id: &str, failure: Option<String>, cx: &mut Cx<Act>) {
        let words = match failure.as_deref() {
            None => {
                self.deck.take(id);
                None
            }
            Some(code::CHANGED | code::UNSUPPORTED) => Some("card.refused"),
            Some(code::NOT_USER) => Some("card.notUser"),
            Some(relay::AWAY) => Some("card.away"),
            Some(_) => {
                if self.deck.take(id).is_some() {
                    self.screen_problem(cx.t("card.expired").to_owned(), Tone::Warn);
                }
                None
            }
        };
        if let Some(card) = self.deck.card(id) {
            card.sent_ms = None;
            card.trouble = words.map(|key| cx.t(key).to_owned()).unwrap_or_default();
        }
        self.show_cards(cx);
    }
}

use fuyu_contracts_agents::{
    Session, Status,
    approvals::{self, Approval, Decide},
    harness::{About, Answered, Hooks, Joined, Setup, Wish},
};
use fuyu_libs_agents::text::{first_line, plain};
use fuyu_plugin::{Cx, api::Caller};
use serde_json::{Map, Value};

use crate::cards::{ApprovalCard, Verdict};
use crate::hooks::Found;
use crate::services::{HarnessV1, RelayV1};
use crate::sessions::{AGENT, SessionExtra, TITLE_LIMIT, visible_session};
use crate::transcript::apps_for_product;
use crate::{Act, Antigravity, hooks_listen};

const NAME: &str = "Antigravity";
const MOST_INPUT: usize = 64 * 1024;
const GREETINGS: [&str; 6] = ["Casual Greeting", "General Greeting", "Simple Greeting", "Initial Greeting", "Friendly Greeting", "Greeting"];
const QUIET: [&str; 6] = ["CommandLine", "command", "Cwd", "cwd", "WaitMsBeforeAsync", "toolSummary"];

fn approval(card: &ApprovalCard) -> Approval {
    let mut input = Map::new();
    input.insert("command".to_owned(), Value::String(card.call.command.clone()));
    let more = card.call.args.iter().filter(|(key, value)| {
        !QUIET.contains(&key.as_str()) && !value.as_str().is_some_and(|text| text.trim().is_empty())
    });
    input.extend(more.map(|(key, value)| (key.clone(), value.clone())));
    let mut input = Value::Object(input).to_string();
    if input.len() > MOST_INPUT {
        let end = (0..=MOST_INPUT).rev().find(|&at| input.is_char_boundary(at)).unwrap_or(0);
        input.truncate(end);
    }
    Approval::new()
        .with_id(card.asked.id.clone())
        .with_digest(card.asked.digest.clone())
        .with_agent(AGENT.to_owned())
        .with_session(card.call.session_id.clone())
        .with_folder(card.call.cwd.clone())
        .with_kind(approvals::Kind::Tool)
        .with_tool(card.call.tool_name.clone())
        .with_input(input)
        .with_at_ms(card.arrived_ms)
        .with_deadline_ms(card.until_ms)
}

fn facts(extra: Option<&SessionExtra>) -> Vec<String> {
    let Some(extra) = extra else { return Vec::new() };
    let named = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
    let model = named(&extra.model).map(|model| match named(&extra.effort) {
        Some(effort) => format!("{model} · {effort}"),
        None => model,
    });
    model.into_iter().collect()
}

impl Antigravity {
    fn about(&self, cx: &Cx<Act>) -> About {
        let cfg = self.effective_config(cx);
        let hooks = match self.hooks {
            Found::Unknown => Hooks::Unknown,
            Found::Absent | Found::Disabled | Found::Missing => Hooks::Missing,
            Found::Ours => Hooks::Ours,
            Found::Partial => Hooks::Partial,
            Found::Old => Hooks::Old,
            Found::Broken => Hooks::Broken,
        };
        let note = match self.hooks {
            _ if self.settings_lost || cfg.mode_invalid => "mode.lost",
            Found::Absent => "hooks.absent",
            Found::Disabled => "hooks.disabled",
            Found::Old => "hooks.oldNote",
            Found::Ours if !self.kept.is_empty() => "hooks.keptNote",
            Found::Missing | Found::Partial if cfg.mode.stops_commands() => "mode.needHooks",
            _ => "",
        };
        let note = if note.is_empty() { String::new() } else { cx.t(note).to_owned() };
        About::new(vec![Joined::new(AGENT.to_owned(), NAME.to_owned())])
            .with_hooks(hooks)
            .with_busy(self.busy)
            .with_taken(self.taken)
            .with_note(note)
            .with_trouble(self.trouble.clone())
    }

    fn listed(&self, cx: &Cx<Act>) -> Vec<Session> {
        let quiet_done = !self.setting_bool(cx, "doneNotice");
        let quiet_waiting = !self.setting_bool(cx, "waitingNotice");
        let visible = self.sessions.iter().filter(|one| visible_session(one, &self.extras));
        visible
            .map(|one| {
                let extra = self.extras.get(&one.id);
                let carded = self.queue.has_session(&one.id);
                let mut told = one.clone();
                if one.status == Status::Waiting && !carded && extra.is_some_and(|extra| extra.turn_over) {
                    told.status = Status::Done;
                    told.your_turn = true;
                }
                if one.status == Status::Waiting && !carded && crate::transcript::offers_help(&one.detail) {
                    told.status = Status::Done;
                    told.your_turn = false;
                }
                if told.status == Status::Done {
                    let asked = self.replies.get(&one.id).filter(|_| told.your_turn).and_then(|reply| reply.lines().rfind(|line| !line.trim().is_empty()));
                    told.last_reply = plain(asked.unwrap_or(&one.detail));
                }
                if GREETINGS.contains(&told.title.trim()) && !told.last_prompt.trim().is_empty() {
                    told.title = first_line(&told.last_prompt, TITLE_LIMIT);
                }
                told
                    .with_quiet_done(quiet_done)
                    .with_quiet_waiting(quiet_waiting)
                    .with_carded(carded)
                    .with_reply_end(self.replies.get(&one.id).cloned().unwrap_or_default())
                    .with_facts(facts(extra))
                    .with_context_used(extra.map_or(0, |extra| extra.context_used))
                    .with_context_window(extra.map_or(0, |extra| extra.context_window))
                    .with_speed(extra.map_or(0, |extra| extra.speed))
                    .with_apps(apps_for_product(extra.and_then(|extra| extra.product)))
            })
            .collect()
    }

    pub(crate) fn report(&mut self, cx: &mut Cx<Act>) {
        let (about, sessions) = (self.about(cx), self.listed(cx));
        let cards: Vec<Approval> = self.queue.active.iter().map(approval).collect();
        let harness = cx.service::<HarnessV1>();
        if self.sent_about.as_ref() != Some(&about) {
            self.sent_about = Some(about.clone());
            let harness = harness.clone();
            cx.send(async move { harness.describe(Caller::default(), about).await });
        }
        if self.sent_cards.as_ref() != Some(&cards) {
            self.sent_cards = Some(cards.clone());
            let harness = harness.clone();
            cx.send(async move { harness.approvals(Caller::default(), cards.into()).await });
        }
        if self.sent_sessions.as_ref() != Some(&sessions) {
            self.sent_sessions = Some(sessions.clone());
            cx.send(async move { harness.put(Caller::default(), sessions.into()).await });
        }
    }

    pub(crate) fn report_again(&mut self) {
        self.sent_about = None;
        self.sent_cards = None;
        self.sent_sessions = None;
    }

    pub(crate) fn now_listed(&mut self, cx: &mut Cx<Act>) {
        self.listed = true;
        std::mem::take(&mut self.late).into_iter().for_each(|decide| self.chosen(decide, cx));
    }

    pub(crate) fn chosen(&mut self, decide: Decide, cx: &mut Cx<Act>) {
        let Some(card) = self.queue.active_mut(&decide.id) else {
            if self.listed {
                self.answered(decide.id, Some(approvals::code::UNKNOWN.to_owned()), cx);
            } else {
                self.late.push(decide);
            }
            return;
        };
        let verdict = match decide.verdict {
            approvals::Verdict::Allow if decide.phone.is_empty() => Some(Verdict::Allow),
            approvals::Verdict::Deny => Some(Verdict::Deny),
            approvals::Verdict::HandBack => Some(Verdict::HandBack),
            _ => None,
        };
        let refused = match verdict {
            _ if card.asked.digest != decide.digest => approvals::code::CHANGED,
            _ if card.sending => approvals::code::SETTLED,
            None => approvals::code::UNSUPPORTED,
            Some(verdict) => {
                card.feedback = decide.message;
                return self.decide(&decide.id, verdict, cx);
            }
        };
        self.answered(decide.id, Some(refused.to_owned()), cx);
    }

    pub(crate) fn answered(&self, id: String, failure: Option<String>, cx: &mut Cx<Act>) {
        let harness = cx.service::<HarnessV1>();
        cx.send(async move { harness.answered(Caller::default(), Answered::new(id).with_failure(failure)).await });
    }

    pub(crate) fn set_up(&mut self, setup: &Setup, cx: &mut Cx<Act>) {
        if !setup.is_for(AGENT) {
            return;
        }
        match setup.wish {
            Wish::Check => {
                self.locate(cx);
                self.refresh_ai(cx);
                let relay = cx.service::<RelayV1>();
                cx.run(async move { relay.listen(Caller::default(), hooks_listen()).await }, |done| {
                    Act::Listened(done.is_err_and(|failure| failure.code == fuyu_system_relay::code::TAKEN))
                });
            }
            Wish::Install | Wish::Uninstall if self.home.is_empty() || self.program.is_empty() => self.later = Some(setup.clone()),
            Wish::Install => self.install_hooks(cx),
            Wish::Uninstall => self.uninstall_hooks(cx),
            _ => {}
        }
    }
}

use fuyu_contracts_agents::Status;
use fuyu_plugin::{Cx, api::Caller};
use fuyu_system_base::timer::{At as TimerAt, Cancel as TimerCancel, Due};
use fuyu_system_relay::{Asked, Reply, Respond, code};
use serde_json::Value;

use crate::cards::{ANSWER_WITHIN_MS, ApprovalCard, ExpiredCard, MIN_ON_ISLAND_MS, Verdict};
use crate::hooks::read_text;
use crate::model::{
    AiInfo, Mode, NoAnswer, VerdictTag, WATCHED_TOOL, cli_decides_alone, is_cli_session, no_answer_denies,
    parse_cli_rules, parse_tool_call, remember_recent,
};
use crate::presence::visible_session_by_id;
use crate::readonly::passes_quietly;
use crate::services::{AiV1, FsV1, RelayV1, TimerV1};
use crate::sessions::{find_or_insert, first_line, place_host};
use crate::transcript;
use crate::triage::{Screen, TRIAGE_TIMEOUT_MS, needs_direct_review, run_triage};
use crate::{Act, Antigravity, ScreenOutcome, ScreeningJob, TriageTag};

pub(crate) const STALE_TIMER_ID: &str = "stale";
pub(crate) const DEADLINE_TIMER_ID: &str = "approval-deadline";
pub(crate) const TRIAGE_TIMER_PREFIX: &str = "triage-";

impl Antigravity {
    pub(crate) fn respond_raw(&self, id: String, digest: String, reply: Reply, cx: &mut Cx<Act>) {
        let relay = cx.service::<RelayV1>();
        cx.send(async move { relay.respond(Caller::default(), Respond { id, digest, reply }).await });
    }

    pub(crate) fn settle_unanswered(
        &mut self,
        asked: Asked,
        command: &str,
        why: NoAnswer,
        mode: Mode,
        now: u64,
        cx: &mut Cx<Act>,
    ) {
        match no_answer_denies(why, mode) {
            Some(reason) => {
                remember_recent(&mut self.recent, now, command, VerdictTag::Unanswered);
                self.respond_raw(asked.id, asked.digest, Reply::Deny(Some(reason.to_owned())), cx);
            }
            None => {
                remember_recent(&mut self.recent, now, command, VerdictTag::Ask);
                self.respond_raw(asked.id, asked.digest, Reply::HandBack, cx);
            }
        }
    }

    pub(crate) fn settle_expired_list(&mut self, expired: Vec<ExpiredCard>, cx: &mut Cx<Act>) {
        if expired.is_empty() {
            return;
        }
        let mode = self.effective_config(cx).mode;
        let now = cx.now_ms();
        for ExpiredCard { card, why } in expired {
            self.settle_unanswered(card.asked, &card.call.command, why, mode, now, cx);
        }
    }

    pub(crate) fn hand_back_all_waiting(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        for job in std::mem::take(&mut self.screening).into_values() {
            self.cancel_triage_timer(&job.asked.id, cx);
            remember_recent(&mut self.recent, now, &job.call.command, VerdictTag::Ask);
            self.respond_raw(job.asked.id, job.asked.digest, Reply::HandBack, cx);
        }
        for card in self.queue.drain_all() {
            if !card.sending {
                remember_recent(&mut self.recent, now, &card.call.command, VerdictTag::Ask);
                self.respond_raw(card.asked.id, card.asked.digest, Reply::HandBack, cx);
            }
        }
    }

    pub(crate) fn cancel_triage_timer(&self, id: &str, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let timer_id = format!("{TRIAGE_TIMER_PREFIX}{id}");
        cx.send(async move {
            let _ = timer.cancel(Caller::default(), TimerCancel { id: timer_id }).await;
            Ok(())
        });
    }

    pub(crate) fn handle_asked(&mut self, asked: Asked, cx: &mut Cx<Act>) {
        if self.queue.contains(&asked.id) || self.screening.contains_key(&asked.id) {
            return;
        }
        if asked.channel != "approval" {
            self.respond_raw(asked.id, asked.digest, Reply::HandBack, cx);
            return;
        }
        let Some(call) = parse_tool_call(&asked.body, &asked.cwd) else {
            self.respond_raw(asked.id, asked.digest, Reply::HandBack, cx);
            return;
        };
        if call.tool_name != WATCHED_TOOL || call.command.trim().is_empty() {
            self.respond_raw(asked.id, asked.digest, Reply::HandBack, cx);
            return;
        }
        let cfg = self.effective_config(cx);
        if cfg.mode == Mode::Turbo {
            self.respond_raw(asked.id, asked.digest, Reply::HandBack, cx);
            return;
        }
        let now = cx.now_ms();
        let arrived_ms = if asked.arrived_ms > 0 { asked.arrived_ms } else { now };
        let until_ms = arrived_ms.saturating_add(ANSWER_WITHIN_MS);
        if until_ms.saturating_sub(now) < MIN_ON_ISLAND_MS {
            self.settle_unanswered(
                asked,
                &call.command,
                NoAnswer::Unasked,
                cfg.mode,
                now,
                cx,
            );
            return;
        }

        let system = cx.system().to_owned();
        if passes_quietly(&call.command, cfg.skip_read_only, &cfg.allow_prefixes, &system) {
            remember_recent(&mut self.recent, now, &call.command, VerdictTag::Skipped);
            self.respond_raw(asked.id, asked.digest, Reply::HandBack, cx);
            return;
        }

        let check_cli = cfg.follow_cli_rules && is_cli_session(call.transcript_path.as_deref());
        let check_ai = cfg.mode == Mode::Triage;
        if check_cli || check_ai {
            let id = asked.id.clone();
            let command = call.command.clone();
            let cwd = call.cwd.clone();
            let direct_review = needs_direct_review(&command);
            self.screening.insert(
                id.clone(),
                ScreeningJob {
                    asked,
                    call,
                    arrived_ms,
                    until_ms,
                },
            );

            if check_ai && !direct_review {
                let timer = cx.service::<TimerV1>();
                let timer_id = format!("{TRIAGE_TIMER_PREFIX}{id}");
                let at_ms = i64::try_from(now.saturating_add(TRIAGE_TIMEOUT_MS)).unwrap_or(i64::MAX);
                cx.send(async move {
                    let _ = timer
                        .at(
                            Caller::default(),
                            TimerAt {
                                id: timer_id,
                                at_ms,
                                notice: None,
                            },
                        )
                        .await;
                    Ok(())
                });
            }

            let fs = cx.service::<FsV1>();
            let ai = cx.service::<AiV1>();
            let gemini = self.hook_spec(cx).gemini;
            let allow_cloud = cfg.allow_cloud_ai;
            cx.run(
                async move {
                    if check_cli && !gemini.is_empty() {
                        let cli_path = format!("{gemini}/antigravity-cli/settings.json");
                        if let Ok(Some(text)) = read_text(&*fs, &cli_path).await
                            && let Ok(val) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
                        {
                            let rules = parse_cli_rules(&val);
                            if cli_decides_alone(&command, &rules, &system) {
                                return ScreenOutcome::CliSkipped;
                            }
                        }
                    }
                    if check_ai {
                        let (status, screen) =
                            run_triage(ai, command, (!cwd.is_empty()).then_some(cwd), allow_cloud).await;
                        let verdict = match screen {
                            Screen::Low => TriageTag::Low,
                            Screen::Review => TriageTag::Review,
                            Screen::NoAi => TriageTag::NoAi,
                        };
                        return ScreenOutcome::Triaged {
                            ready: status.as_ref().map(|s| s.ready),
                            local: status.as_ref().map(|s| s.local),
                            verdict,
                        };
                    }
                    ScreenOutcome::NeedCard
                },
                move |outcome| Act::Screened { id, outcome },
            );
            return;
        }

        self.present_card(ApprovalCard::new(asked, call, now), cx);
    }

    pub(crate) fn finish_screen(&mut self, id: &str, outcome: ScreenOutcome, cx: &mut Cx<Act>) {
        self.cancel_triage_timer(id, cx);
        let Some(job) = self.screening.remove(id) else { return };
        let now = cx.now_ms();
        match outcome {
            ScreenOutcome::CliSkipped => {
                remember_recent(&mut self.recent, now, &job.call.command, VerdictTag::Skipped);
                self.respond_raw(job.asked.id, job.asked.digest, Reply::HandBack, cx);
            }
            ScreenOutcome::Triaged { ready, local, verdict } => {
                if let (Some(r), Some(l)) = (ready, local) {
                    self.ai_info = AiInfo { ready: r, local: l };
                }
                match verdict {
                    TriageTag::Low => {
                        remember_recent(&mut self.recent, now, &job.call.command, VerdictTag::Low);
                        self.respond_raw(job.asked.id, job.asked.digest, Reply::HandBack, cx);
                    }
                    TriageTag::NoAi => {
                        remember_recent(&mut self.recent, now, &job.call.command, VerdictTag::NoAi);
                        self.respond_raw(job.asked.id, job.asked.digest, Reply::HandBack, cx);
                    }
                    TriageTag::Review => {
                        let card = ApprovalCard {
                            asked: job.asked,
                            call: job.call,
                            arrived_ms: job.arrived_ms,
                            until_ms: job.until_ms,
                            shown_ms: None,
                            feedback: String::new(),
                            sending: false,
                            seq: 0,
                        };
                        self.present_card(card, cx);
                    }
                }
            }
            ScreenOutcome::NeedCard => {
                let card = ApprovalCard {
                    asked: job.asked,
                    call: job.call,
                    arrived_ms: job.arrived_ms,
                    until_ms: job.until_ms,
                    shown_ms: None,
                    feedback: String::new(),
                    sending: false,
                    seq: 0,
                };
                self.present_card(card, cx);
            }
        }
    }

    pub(crate) fn present_card(&mut self, card: ApprovalCard, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let session_id = card.call.session_id.clone();
        let cwd = card.call.cwd.clone();
        let detail = first_line(&format!("{} {}", card.call.tool_name, card.call.command), 100);
        let ancestors = card.asked.ancestors.clone();
        let env_map = card.asked.env.clone();
        let transcript = card.call.transcript_path.clone();

        match self.queue.enqueue(card, now) {
            Ok(()) => {
                let session = find_or_insert(&mut self.sessions, &session_id, now);
                session.status = Status::Waiting;
                session.ended = false;
                session.updated_ms = now;
                session.detail = detail;
                if !cwd.is_empty() {
                    session.folder = cwd;
                }
                if let Some(tp) = &transcript {
                    let extra = self.extras.or_default(session_id.clone());
                    if extra.transcript_path.is_none() {
                        extra.transcript_path = Some(tp.clone());
                    }
                    if let Some(prod) = transcript::product_of_transcript(tp) {
                        extra.product = Some(prod);
                    }
                }
                place_host(&mut self.sessions, &session_id, &ancestors, &env_map);
                if visible_session_by_id(&self.sessions, &self.extras, &session_id) {
                    self.unseen.insert(session_id.clone());
                }
                self.schedule_enrich(&session_id, false, false, cx);
            }
            Err(expired) => {
                self.settle_expired_list(vec![*expired], cx);
            }
        }
    }

    pub(crate) fn handle_gone(&mut self, id: &str, cx: &mut Cx<Act>) {
        if self.screening.remove(id).is_some() {
            self.cancel_triage_timer(id, cx);
            return;
        }
        let now = cx.now_ms();
        let (_, expired) = self.queue.remove_any(id, now);
        self.settle_expired_list(expired, cx);
    }

    pub(crate) fn decide(&mut self, id: &str, verdict: Verdict, cx: &mut Cx<Act>) {
        let Some(card) = self.queue.active_mut(id) else { return };
        if card.sending {
            return;
        }
        let respond = card.respond(verdict);
        card.sending = true;
        let session_id = card.call.session_id.clone();
        let command = card.call.command.clone();
        self.saw(&session_id, cx);
        if verdict == Verdict::HandBack {
            self.jump(&session_id, false, cx);
        }
        let (relay, id_owned) = (cx.service::<RelayV1>(), id.to_owned());
        cx.run(
            async move { relay.respond(Caller::default(), respond).await },
            move |done| Act::Decided {
                id: id_owned,
                verdict,
                command,
                failure: done.err().map(|f| f.code),
            },
        );
    }

    pub(crate) fn decided(
        &mut self,
        id: &str,
        verdict: Verdict,
        command: &str,
        failure: Option<String>,
        cx: &mut Cx<Act>,
    ) {
        let now = cx.now_ms();
        match failure.as_deref() {
            None => {
                self.trouble.clear();
                let tag = match verdict {
                    Verdict::Allow => VerdictTag::Allow,
                    Verdict::Deny => VerdictTag::Deny,
                    Verdict::HandBack => VerdictTag::Ask,
                };
                remember_recent(&mut self.recent, now, command, tag);
                let (removed, expired) = self.queue.remove_active(id, now);
                self.settle_expired_list(expired, cx);
                if let Some(card) = removed {
                    let sid = card.call.session_id;
                    if verdict != Verdict::HandBack
                        && !self.queue.has_session(&sid)
                        && let Some(session) = self.sessions.iter_mut().find(|s| s.id == sid)
                    {
                        session.status = Status::Working;
                        session.updated_ms = now;
                    }
                }
            }
            Some(refused @ (code::CHANGED | code::UNSUPPORTED | code::NOT_USER)) => {
                let key = if refused == code::NOT_USER {
                    "card.notUser"
                } else {
                    "card.refused"
                };
                self.trouble = cx.t(key).to_owned();
                if let Some(card) = self.queue.active_mut(id) {
                    card.sending = false;
                }
            }
            Some(_) => {
                self.trouble = cx.t("card.expired").to_owned();
                let (_, expired) = self.queue.remove_active(id, now);
                self.settle_expired_list(expired, cx);
            }
        }
    }

    pub(crate) fn give_back_shown(&mut self, cx: &mut Cx<Act>) {
        self.banner = None;
        let now = cx.now_ms();
        let showing = self.showing.clone();
        let (removed, expired) = self.queue.remove_active(&showing, now);
        if let Some(card) = removed {
            remember_recent(&mut self.recent, now, &card.call.command, VerdictTag::Ask);
            self.respond_raw(card.asked.id, card.asked.digest, Reply::HandBack, cx);
        }
        self.settle_expired_list(expired, cx);
        self.show(cx);
    }

    pub(crate) fn handle_due(&mut self, due: Due, cx: &mut Cx<Act>) {
        if due.id == STALE_TIMER_ID {
            self.stale_alarm = None;
            return;
        }
        if due.id == DEADLINE_TIMER_ID {
            self.deadline_alarm = None;
            let now = cx.now_ms();
            let expired = self.queue.sweep(now);
            self.settle_expired_list(expired, cx);
            return;
        }
        if let Some(id) = due.id.strip_prefix(TRIAGE_TIMER_PREFIX)
            && let Some(job) = self.screening.remove(id)
        {
            let now = cx.now_ms();
            remember_recent(&mut self.recent, now, &job.call.command, VerdictTag::NoAi);
            self.respond_raw(job.asked.id, job.asked.digest, Reply::HandBack, cx);
        }
    }
}

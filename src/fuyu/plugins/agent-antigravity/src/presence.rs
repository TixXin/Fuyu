use std::collections::BTreeMap;

use fuyu_contracts_agents::{
    Session, Status,
    agents::Key,
    jump::{Goto, Landed, Reach, Sessions as JumpSessions, Why},
};
use fuyu_plugin::{
    Cx, Env,
    api::{Caller, Point},
    view::{Banner, Level, Tone, icon},
};
use fuyu_system_base::timer::{At as TimerAt, Cancel as TimerCancel};
use fuyu_system_desktop::windows::Window;
use fuyu_system_relay::{Reply, Told};

use crate::approval::{DEADLINE_TIMER_ID, STALE_TIMER_ID};
use crate::services::{AgentsV1, FsV1, HarnessV1, TerminalsV1, TimerV1, WindowsV1};
use crate::sessions::{
    AGENT, BG_STALE_MS, Happened, ORCA_WAITING_STALE_MS, SessionExtra, apply_hook, find_or_insert, folder_name,
    in_orca, parse_hook_payload, place_host, visible_session,
};
use crate::transcript::{apps_for_product, context_percent, enrich_session, parse_statusline_snapshot};
use crate::view::Said;
use crate::{Act, Antigravity};

const NOTICE_TTL_MS: u64 = 6_000;
const JUMP_TTL_MS: u64 = 5_000;

pub(crate) fn visible_session_by_id(
    sessions: &[Session],
    extras: &BTreeMap<String, SessionExtra>,
    session_id: &str,
) -> bool {
    sessions
        .iter()
        .find(|s| s.id == session_id)
        .is_some_and(|s| visible_session(s, extras))
}

fn jump_words(env: &Env, landed: &Landed) -> Option<String> {
    let mut parts = Vec::new();
    if landed.reach == Reach::Nowhere {
        let reason = landed.why.map(|why| match why {
            Why::Ended => "jump.ended",
            Why::NotRunning => "jump.notRunning",
            Why::Hidden => "jump.hidden",
            Why::Refused => "jump.refused",
        });
        parts.push(match reason {
            Some(key) => env.tf("jump.because", &[("why", &env.t(key))]),
            None => env.t("jump.nowhere").to_owned(),
        });
    } else if landed.why == Some(Why::Refused) {
        parts.push(env.t("jump.refused").to_owned());
    } else if landed.reach == Reach::Window {
        parts.push(env.t("jump.window").to_owned());
    }
    if !landed.extension.is_empty() {
        parts.push(env.tf("jump.extension", &[("editor", &landed.extension)]));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

impl Antigravity {
    pub(crate) fn handle_told(&mut self, told: Told, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        if told.channel == "statusline" {
            if let Some(snap) = parse_statusline_snapshot(&told.body) {
                let pct = snap
                    .current_tokens
                    .and_then(|toks| context_percent(toks, snap.window_size));
                if let Some(pct) = pct {
                    self.extras.entry(snap.session_id.clone()).or_default().context_percent = Some(pct);
                }
                self.statuslines.insert(snap.session_id.clone(), snap);
            }
            return;
        }
        if told.channel != "status" {
            return;
        }
        let arg_phase = told.args.get(1).map(String::as_str);
        let Some(payload) = parse_hook_payload(&told.body, arg_phase, &told.cwd) else {
            return;
        };
        let session_id = payload.session_id.clone();
        let phase = payload.phase.clone();
        let happened = apply_hook(
            &mut self.sessions,
            &mut self.extras,
            &mut self.replies,
            &payload,
            now,
        );
        place_host(&mut self.sessions, &session_id, &told.ancestors, &told.env);

        if matches!(phase.as_str(), "Stop" | "StopFailure" | "SessionEnd" | "Interrupt") {
            let screening_ids: Vec<String> = self
                .screening
                .iter()
                .filter(|(_, job)| job.call.session_id == session_id)
                .map(|(k, _)| k.clone())
                .collect();
            for sid in screening_ids {
                if let Some(job) = self.screening.remove(&sid) {
                    self.cancel_triage_timer(&sid, cx);
                    self.respond_raw(job.asked.id, job.asked.digest, Reply::HandBack, cx);
                }
            }
            for card in self.queue.drain_session(&session_id) {
                if !card.sending {
                    self.respond_raw(card.asked.id, card.asked.digest, Reply::HandBack, cx);
                }
            }
        }

        for card in &self.queue.active {
            if let Some(session) = self.sessions.iter_mut().find(|s| s.id == card.call.session_id) {
                session.status = Status::Waiting;
                session.ended = false;
            }
        }

        let live_notice = told.arrived_ms != 0;
        if live_notice && happened != Happened::Nothing {
            if visible_session_by_id(&self.sessions, &self.extras, &session_id) {
                self.unseen.insert(session_id.clone());
            }
            self.notify(happened, &session_id, cx);
        }

        let was_stop = phase == "Stop";
        self.schedule_enrich(&session_id, was_stop, live_notice, cx);
    }

    pub(crate) fn schedule_enrich(
        &self,
        session_id: &str,
        was_stop: bool,
        live_notice: bool,
        cx: &mut Cx<Act>,
    ) {
        let Some(extra) = self.extras.get(session_id) else { return };
        if extra.archived {
            return;
        }
        let fs = cx.service::<FsV1>();
        let sid = session_id.to_owned();
        let gemini = self.hook_spec(cx).gemini;
        let brain_dir = extra.brain_dir.clone();
        let transcript_path = extra.transcript_path.clone();
        let need_head = !extra.head_checked && extra.annotation_title.is_none();
        cx.run(
            async move {
                Some(enrich_session(&*fs, sid, gemini, brain_dir, transcript_path, need_head).await)
            },
            move |data| Act::Enriched {
                was_stop,
                live_notice,
                data,
            },
        );
    }

    pub(crate) fn notify(&mut self, happened: Happened, session_id: &str, cx: &mut Cx<Act>) {
        if !visible_session_by_id(&self.sessions, &self.extras, session_id) {
            return;
        }
        let setting = match happened {
            Happened::Nothing => return,
            Happened::Done | Happened::Failed => "doneNotice",
            Happened::Waiting => "waitingNotice",
        };
        if self.setting_bool(cx, setting) && !self.queue.has_session(session_id) {
            self.look(Some((session_id.to_owned(), happened)), cx);
        }
    }

    pub(crate) fn build_notice(&self, happened: Happened, session_id: &str, env: &Env) -> Option<Banner> {
        let (key, tone) = match happened {
            Happened::Nothing => return None,
            Happened::Done => ("notice.done", Tone::Good),
            Happened::Failed => ("notice.failed", Tone::Danger),
            Happened::Waiting => ("notice.waiting", Tone::Warn),
        };
        let session = self.sessions.iter().find(|s| s.id == session_id)?;
        if !visible_session(session, &self.extras) {
            return None;
        }
        let body = if session.title.is_empty() {
            let folder = folder_name(&session.folder);
            if folder.is_empty() {
                env.t("sessions.untitled").to_owned()
            } else {
                folder.to_owned()
            }
        } else {
            session.title.clone()
        };
        Some(Banner {
            title: env.t(key).to_owned(),
            body,
            icon: icon("terminal").source.into(),
            tone,
            level: Level::Active,
            ttl_ms: NOTICE_TTL_MS,
            ..Banner::default()
        })
    }

    pub(crate) fn goto(&self, id: &str) -> Option<Goto> {
        let session = self.sessions.iter().find(|s| s.id == id)?;
        let product = self.extras.get(id).and_then(|e| e.product);
        Some(Goto {
            agent: session.agent.clone(),
            session: session.id.clone(),
            folder: session.folder.clone(),
            title: session.title.clone(),
            reply: self.replies.get(id).cloned().unwrap_or_default(),
            host: session.host.clone(),
            remote: session.remote,
            link: session.link.clone(),
            apps: apps_for_product(product),
        })
    }

    pub(crate) fn jump(&mut self, id: &str, asked: bool, cx: &mut Cx<Act>) {
        let Some(goto) = self.goto(id) else { return };
        self.said = None;
        let banner = cx.surface().is_some_and(|s| s.point == Point::Banner);
        let (terminals, id_owned) = (cx.service::<TerminalsV1>(), id.to_owned());
        cx.run(
            async move { terminals.jump(Caller::default(), goto).await },
            move |done| Act::Jumped {
                id: id_owned,
                banner,
                asked,
                landed: done.ok(),
            },
        );
    }

    pub(crate) fn jumped(
        &mut self,
        id: &str,
        banner: bool,
        asked: bool,
        landed: Option<Landed>,
        cx: &mut Cx<Act>,
    ) {
        let (words, short) = match landed {
            None => (asked.then(|| cx.t("jump.missing").to_owned()), true),
            Some(landed) => {
                if landed.reach != Reach::Nowhere {
                    self.saw(id, cx);
                }
                let text = jump_words(cx, &landed);
                (text, landed.reach == Reach::Nowhere || landed.why.is_some())
            }
        };
        let Some(words) = words else { return };
        if banner {
            let said = Banner {
                title: words,
                icon: icon("terminal").source.into(),
                tone: if short { Tone::Warn } else { Tone::Accent },
                level: Level::Active,
                ttl_ms: JUMP_TTL_MS,
                ..Banner::default()
            };
            cx.banner("jump", &said);
        } else {
            self.said_count += 1;
            self.said = Some(Said {
                number: self.said_count,
                words,
                short,
            });
        }
    }

    pub(crate) fn saw(&mut self, id: &str, cx: &mut Cx<Act>) {
        if !self.unseen.remove(id) {
            return;
        }
        let key = Key {
            agent: AGENT.to_owned(),
            id: id.to_owned(),
        };
        let harness = cx.service::<HarnessV1>();
        cx.send(async move {
            let _ = harness.seen(Caller::default(), vec![key]).await;
            Ok(())
        });
    }

    pub(crate) fn watch_front(&mut self, cx: &mut Cx<Act>) {
        match self.watching_front.take() {
            Some(watch) if self.unseen.is_empty() => {
                cx.unwatch(watch);
                self.front_window = None;
            }
            None if !self.unseen.is_empty() => {
                let on_front = |win: Option<Window>| Act::Front(win.map(|w| w.id));
                self.watching_front = Some(cx.watch(WindowsV1::front(), (), on_front));
            }
            kept => self.watching_front = kept,
        }
    }

    pub(crate) fn front_changed(&mut self, window: Option<u64>, cx: &mut Cx<Act>) {
        if window == self.front_window {
            return;
        }
        self.front_window = window;
        if window.is_some() && !self.unseen.is_empty() {
            self.look(None, cx);
        }
    }

    pub(crate) fn look(&mut self, notice: Option<(String, Happened)>, cx: &mut Cx<Act>) {
        let finished = notice.as_ref().map(|(id, _)| id);
        let asked = self.sessions.iter().filter(|one| {
            !one.remote
                && visible_session(one, &self.extras)
                && (!one.ended || self.unseen.contains(&one.id) || finished == Some(&one.id))
        });
        let mut sessions: Vec<Goto> = asked.filter_map(|one| self.goto(&one.id)).collect();
        let (agents, terminals) = (cx.service::<AgentsV1>(), cx.service::<TerminalsV1>());
        cx.run(
            async move {
                let others = agents.sessions(Caller::default(), ()).await.unwrap_or_default();
                for other in others.into_iter().filter(|o| o.agent != AGENT && !o.ended && !o.remote) {
                    sessions.push(Goto {
                        agent: other.agent,
                        session: other.id,
                        folder: other.folder,
                        title: other.title,
                        host: other.host,
                        remote: other.remote,
                        link: other.link,
                        ..Goto::default()
                    });
                }
                let front = terminals
                    .in_front(Caller::default(), JumpSessions { sessions })
                    .await
                    .unwrap_or_default();
                <[String; 1]>::try_from(front).ok().map(|[only]| only)
            },
            move |front| Act::Looked { front, notice },
        );
    }

    pub(crate) fn looked(&mut self, front: Option<String>, notice: Option<(String, Happened)>, cx: &mut Cx<Act>) {
        if let Some(front_id) = &front {
            self.saw(front_id, cx);
        }
        let Some((id, happened)) = notice else { return };
        if front.as_ref() != Some(&id)
            && !self.queue.has_session(&id)
            && let Some(banner) = self.build_notice(happened, &id, cx)
        {
            cx.banner("notice", &banner);
        }
    }

    pub(crate) fn upkeep(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let expired = self.queue.sweep(now);
        self.settle_expired_list(expired, cx);

        for card in &self.queue.active {
            let session = find_or_insert(&mut self.sessions, &card.call.session_id, now);
            session.status = Status::Waiting;
            session.ended = false;
        }

        let mut next_stale: Option<u64> = None;
        for session in &mut self.sessions {
            if session.agent != AGENT {
                AGENT.clone_into(&mut session.agent);
            }
            if session.status == Status::Working
                && let Some(bg_since) = self.extras.get(&session.id).and_then(|e| e.bg_waiting_since)
            {
                let bg_due = bg_since.saturating_add(BG_STALE_MS);
                if now >= bg_due {
                    session.status = Status::Done;
                    if let Some(ext) = self.extras.get_mut(&session.id) {
                        ext.bg_waiting_since = None;
                    }
                } else {
                    next_stale = Some(next_stale.map_or(bg_due, |cur| cur.min(bg_due)));
                }
            }

            let carded = self.queue.has_session(&session.id);
            let left = !carded && !session.ended && session.status == Status::Waiting && in_orca(session);
            let due = session.updated_ms.saturating_add(ORCA_WAITING_STALE_MS);
            session.stale = left && now >= due;
            if left && !session.stale {
                next_stale = Some(next_stale.map_or(due, |cur| cur.min(due)));
            }
        }

        if next_stale != self.stale_alarm {
            let timer = cx.service::<TimerV1>();
            if let Some(at_ms) = next_stale {
                let req = TimerAt {
                    id: STALE_TIMER_ID.to_owned(),
                    at_ms: i64::try_from(at_ms).unwrap_or(i64::MAX),
                    notice: None,
                };
                cx.send(async move {
                    let _ = timer.at(Caller::default(), req).await;
                    Ok(())
                });
            } else {
                cx.send(async move {
                    let _ = timer
                        .cancel(
                            Caller::default(),
                            TimerCancel {
                                id: STALE_TIMER_ID.to_owned(),
                            },
                        )
                        .await;
                    Ok(())
                });
            }
            self.stale_alarm = next_stale;
        }

        let next_deadline = self.queue.next_deadline();
        if next_deadline != self.deadline_alarm {
            let timer = cx.service::<TimerV1>();
            if let Some(at_ms) = next_deadline {
                let req = TimerAt {
                    id: DEADLINE_TIMER_ID.to_owned(),
                    at_ms: i64::try_from(at_ms).unwrap_or(i64::MAX),
                    notice: None,
                };
                cx.send(async move {
                    let _ = timer.at(Caller::default(), req).await;
                    Ok(())
                });
            } else {
                cx.send(async move {
                    let _ = timer
                        .cancel(
                            Caller::default(),
                            TimerCancel {
                                id: DEADLINE_TIMER_ID.to_owned(),
                            },
                        )
                        .await;
                    Ok(())
                });
            }
            self.deadline_alarm = next_deadline;
        }
    }

    pub(crate) fn prune(&mut self) {
        let sessions = &self.sessions;
        let extras = &self.extras;
        self.replies.retain(|id, _| sessions.iter().any(|s| s.id == *id));
        self.unseen.retain(|id| {
            sessions.iter().any(|s| {
                s.id == *id
                    && visible_session(s, extras)
                    && matches!(s.status, Status::Done | Status::Failed | Status::Waiting)
            })
        });
    }

    pub(crate) fn report_sessions(&mut self, cx: &mut Cx<Act>) {
        let quiet_done = !self.setting_bool(cx, "doneNotice");
        let quiet_waiting = !self.setting_bool(cx, "waitingNotice");
        let visible_list: Vec<Session> = self
            .sessions
            .iter()
            .filter(|s| visible_session(s, &self.extras))
            .map(|s| Session { quiet_done, quiet_waiting, carded: self.queue.has_session(&s.id), ..s.clone() })
            .collect();
        if self.sent_sessions.as_ref() == Some(&visible_list) {
            return;
        }
        self.sent_sessions = Some(visible_list.clone());
        let harness = cx.service::<HarnessV1>();
        cx.send(async move {
            let _ = harness.put(Caller::default(), visible_list).await;
            Ok(())
        });
    }
}

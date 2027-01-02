use fuyu_contracts_agents::Status;
use fuyu_plugin::{Cx, api::Caller};
use fuyu_system_base::timer::{At as TimerAt, Cancel as TimerCancel};
use fuyu_system_relay::{Reply, Told};

use crate::approval::{DEADLINE_TIMER_ID, STALE_TIMER_ID};
use crate::services::{FsV1, TimerV1};
use crate::sessions::{
    AGENT, BG_STALE_MS, LOOK_MS, ORCA_WAITING_STALE_MS, SILENT_MS, apply_hook, find_or_insert, in_orca, parse_hook_payload, place_host,
};
use crate::transcript::{enrich_session, parse_statusline_snapshot};
use crate::{Act, Antigravity};

impl Antigravity {
    pub(crate) fn handle_told(&mut self, told: Told, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        if told.channel == "statusline" {
            if let Some(snap) = parse_statusline_snapshot(&told.body) {
                if let Some(tokens) = snap.current_tokens {
                    self.extras.or_default(snap.session_id.clone()).fills(tokens, snap.window_size);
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
        apply_hook(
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
                .entries()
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

        let was_stop = phase == "Stop";
        self.schedule_enrich(&session_id, was_stop, cx);
    }

    pub(crate) fn schedule_enrich(
        &self,
        session_id: &str,
        was_stop: bool,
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
                data,
            },
        );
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
        let mut quiet = Vec::new();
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
            let extra = self.extras.get_mut(&session.id);
            let waits = extra.as_ref().is_some_and(|extra| extra.bg_waiting_since.is_some());
            let runs = !carded && !session.ended && session.status == Status::Working && !waits;
            let silent = session.updated_ms.saturating_add(if runs { SILENT_MS } else { ORCA_WAITING_STALE_MS });
            let stale = (left || runs) && now >= silent;
            let mut due = silent;
            if runs && let Some(extra) = extra {
                let look = session.updated_ms.saturating_add(LOOK_MS);
                if now < look {
                    due = look;
                } else if extra.looked_ms != session.updated_ms || (stale && !session.stale) {
                    extra.looked_ms = session.updated_ms;
                    quiet.push(session.id.clone());
                }
            }
            session.stale = stale;
            if (left || runs) && !stale {
                next_stale = Some(next_stale.map_or(due, |cur| cur.min(due)));
            }
        }
        for id in quiet {
            self.schedule_enrich(&id, false, cx);
        }

        if next_stale != self.stale_alarm {
            let timer = cx.service::<TimerV1>();
            if let Some(at_ms) = next_stale {
                let req = TimerAt::new(STALE_TIMER_ID.to_owned(), i64::try_from(at_ms).unwrap_or(i64::MAX));
                cx.send(async move {
                    let _ = timer.at(Caller::default(), req).await;
                    Ok(())
                });
            } else {
                cx.send(async move {
                    let _ = timer
                        .cancel(
                            Caller::default(),
                            TimerCancel::new(STALE_TIMER_ID.to_owned()),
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
                let req = TimerAt::new(DEADLINE_TIMER_ID.to_owned(), i64::try_from(at_ms).unwrap_or(i64::MAX));
                cx.send(async move {
                    let _ = timer.at(Caller::default(), req).await;
                    Ok(())
                });
            } else {
                cx.send(async move {
                    let _ = timer
                        .cancel(
                            Caller::default(),
                            TimerCancel::new(DEADLINE_TIMER_ID.to_owned()),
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
        self.replies.retain(|id| sessions.iter().any(|s| s.id == id));
    }
}

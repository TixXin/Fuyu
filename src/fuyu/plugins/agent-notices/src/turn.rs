use fuyu_contracts_agents::{
    Session,
    agents::AgentsV1,
    jump::{Goto, Sessions as JumpSessions, TerminalsV1},
};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::Tone;
use fuyu_plugin::{Cx, Env};
use fuyu_system_base::timer::{At, Cancel, TimerV1};
use fuyu_system_data::fs::FsV1;
use fuyu_system_integration::shell::{Open as ShellOpen, ShellIntegrationV1};
use fuyu_system_legacy::LegacyV1;

use crate::detect::{
    AlertKind, AlertKinds, Detected, StartedMode, answered, clearly_in_front, has_seen, parse_key, remember_seen,
    seen_token, session_key, session_title,
};
use crate::settings::{PreviewEvent, preview_switched_off, sample_detected};
use crate::sounds::{
    BUILTIN_PACK, SoundEvent, SoundPrefs, changes, local_minutes_of, pick, reminder_sound,
};
use crate::stack::{
    NoticeDwell, NoticeEntry, NoticeStay, TEST_HANDLED_MS, add_notices, next_deadline,
    prune_notices, record_recent, sync_recent,
};
use crate::view::build_banner;
use crate::{
    Act, AgentNotices, BANNER_SLOT, DONE_SLOT, FAILED_SLOT, FRONT_CHECK_MS, TEST_BANNER_SLOT, TIMER_DWELL, TIMER_IDLE,
    TIMER_REMIND, TIMER_TEST, old, packs,
};

fn goto_of(session: &Session) -> Goto {
    Goto::new()
        .with_agent(session.agent.clone())
        .with_session(session.id.clone())
        .with_folder(session.folder.clone())
        .with_title(session_title(session))
        .with_reply(if session.reply_end.is_empty() { session.detail.clone() } else { session.reply_end.clone() })
        .with_host(if session.remote {
            Default::default()
        } else {
            session.host.clone()
        })
        .with_remote(session.remote)
        .with_link(session.link.clone())
        .with_apps(Vec::new())
}

pub(crate) fn set_or_cancel_timer(id: &str, at_ms: Option<u64>, cx: &mut Cx<Act>) {
    let timer = cx.service::<TimerV1>();
    let id = id.to_owned();
    match at_ms {
        Some(ms) => {
            let at = At::new(id, i64::try_from(ms).unwrap_or(i64::MAX));
            cx.send(async move { timer.at(Caller::default(), at).await });
        }
        None => {
            cx.send(async move { timer.cancel(Caller::default(), Cancel::new(id)).await.map(drop) });
        }
    }
}

pub(crate) fn unseen_in(seen: &[(String, u64)], session: &Session) -> bool {
    session.unseen && !has_seen(seen, &session_key(session), seen_token(session))
}

fn has_card(item: &Detected) -> bool {
    item.session.carded && item.kind == AlertKind::Waiting
}

fn slot_of(kind: AlertKind) -> &'static str {
    match kind {
        AlertKind::Waiting => BANNER_SLOT,
        AlertKind::Failed => FAILED_SLOT,
        AlertKind::Started | AlertKind::Completed => DONE_SLOT,
    }
}

impl AgentNotices {
    pub fn read_kinds(&self, env: &Env) -> AlertKinds {
        let started_raw: String = env.setting("agentAlertStarted");
        AlertKinds {
            started: StartedMode::parse(&started_raw),
            completed: env.setting("agentAlertCompleted"),
            failed: env.setting("agentAlertFailed"),
            approval: env.setting("agentAlertApproval"),
            question: env.setting("agentAlertQuestion"),
        }
    }

    pub fn effective_local_ms(&self, env: &Env) -> u64 {
        match self.utc_offset_override {
            Some(offset_min) => env
                .now_ms()
                .saturating_add_signed(i64::from(offset_min) * 60_000),
            None => env.local_ms(),
        }
    }

    pub fn is_unseen(&self, session: &Session) -> bool {
        unseen_in(&self.seen, session)
    }

    pub(crate) fn mark_seen_session(&mut self, session: &Session) {
        remember_seen(&mut self.seen, session_key(session), seen_token(session));
    }

    pub(crate) fn ensure_pack_default(&mut self) {
        if self.pack.is_empty() {
            self.pack = BUILTIN_PACK.to_owned();
        }
    }

    pub(crate) fn start_migration(&self, cx: &mut Cx<Act>) {
        let legacy = cx.service::<LegacyV1>();
        let fs = cx.service::<FsV1>();
        let hidden = self.hidden_legacy_packs.clone();
        cx.run(old::migrate(legacy, fs, hidden), Act::MigrationDone);
    }

    pub(crate) fn reload_packs(&self, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        let data_dir = cx.data_dir().to_owned();
        let legacy_home = self.legacy_home.clone();
        let hidden = self.hidden_legacy_packs.clone();
        cx.run(
            packs::list_all_packs(fs, data_dir, legacy_home, hidden),
            Act::PacksLoaded,
        );
    }

    pub(crate) fn fetch_sessions(&self, cx: &mut Cx<Act>) {
        let agents = cx.service::<AgentsV1>();
        cx.run(
            async move { agents.sessions(Caller::default(), ()).await },
            Act::SessionsFetched,
        );
    }

    pub(crate) fn receive_sessions(&mut self, sessions: Vec<Session>, cx: &mut Cx<Act>) {
        let sessions: Vec<Session> = sessions.into_iter().map(answered).collect();
        self.loaded = true;
        self.agents_error = None;
        let boot = std::mem::replace(&mut self.boot_scan, false);
        let candidates: Vec<Goto> = sessions
            .iter()
            .filter(|one| one.listed && !one.ended && !one.remote)
            .map(goto_of)
            .collect();
        if candidates.is_empty() {
            self.evaluate(sessions, Vec::new(), boot, cx);
            return;
        }
        let terminals = cx.service::<TerminalsV1>();
        cx.run(
            async move {
                let raw = terminals
                    .in_front(Caller::default(), JumpSessions::new(candidates))
                    .await
                    .unwrap_or_default();
                (sessions, raw)
            },
            move |(sessions, raw)| {
                let front_ids = clearly_in_front(&raw, &sessions);
                Act::Evaluated {
                    sessions,
                    front_ids,
                    boot,
                }
            },
        );
    }

    pub(crate) fn evaluate(
        &mut self,
        sessions: Vec<Session>,
        front_ids: Vec<String>,
        boot: bool,
        cx: &mut Cx<Act>,
    ) {
        let now_ms = cx.now_ms();
        self.front_checked_ms = now_ms;
        for session in sessions
            .iter()
            .filter(|s| s.listed && front_ids.contains(&s.id))
        {
            if self.is_unseen(session) {
                self.mark_seen_session(session);
            }
        }

        let kinds = self.read_kinds(cx);
        let dwell = NoticeDwell::read(cx);
        let sound_prefs = SoundPrefs::read(cx);
        let local_mins = local_minutes_of(self.effective_local_ms(cx));

        let detected = self
            .looks
            .detect(&sessions, &kinds, |s| unseen_in(&self.seen, s), boot, now_ms);
        let mut recorded_stamps = Vec::with_capacity(detected.len());
        let mut shown_alerts: Vec<Detected> = Vec::new();
        for item in detected {
            let token = seen_token(&item.session);
            recorded_stamps.push((item.key.clone(), item.kind, token));
            if !front_ids.contains(&item.session.id) && !has_card(&item) {
                shown_alerts.push(item);
            }
        }

        let remind_s: u64 = cx.setting("agentRemindSeconds");
        let due_reminders = self.reminders.sync_and_take_due(
            &sessions,
            now_ms,
            remind_s.saturating_mul(1_000),
            &kinds,
            |s| unseen_in(&self.seen, s),
        );
        let mut reminder_alerts: Vec<Detected> = Vec::new();
        for item in due_reminders {
            if !front_ids.contains(&item.session.id) {
                reminder_alerts.push(item);
            }
        }

        let mut to_play = Vec::new();
        if !boot {
            let change_candidates = changes(&self.looks, &sessions, now_ms);
            if let Some(ev) = pick(change_candidates, &sound_prefs, local_mins, &front_ids) {
                to_play.push(ev);
            }
        }
        let idle_candidates = self.idle.take_due(&sessions, |s| unseen_in(&self.seen, s), now_ms);
        if !boot
            && let Some(ev) = pick(idle_candidates, &sound_prefs, local_mins, &front_ids)
        {
            to_play.push(ev);
        }
        if let Some(last) = reminder_alerts.last() {
            let ev = reminder_sound(&last.session);
            if sound_prefs.audible(ev, local_mins)
                && !(sound_prefs.quiet_when_in_front && front_ids.contains(&last.session.id))
            {
                to_play.push(ev);
            }
        }

        self.looks.advance(&sessions, &recorded_stamps, now_ms);
        self.sessions = sessions;

        let expired = prune_notices(
            &mut self.stack,
            &self.sessions,
            |s| unseen_in(&self.seen, s),
            now_ms,
            dwell.hover_max_ms,
        );
        if !expired.is_empty() {
            let recent_on: bool = cx.setting("agentNoticeRecentBar");
            let recent_lim: usize = cx.setting("agentNoticeRecentLimit");
            record_recent(&mut self.recent, &expired, recent_on, recent_lim, now_ms);
        }

        shown_alerts.extend(reminder_alerts.into_iter().filter(|item| !has_card(item)));
        add_notices(
            &mut self.stack,
            shown_alerts,
            &dwell,
            now_ms,
            false,
            &mut self.order_seq,
        );
        sync_recent(&mut self.recent, &self.sessions);

        for ev in to_play {
            self.play_sound(ev, sound_prefs.gain(), cx);
        }
        self.sync_banners_and_timers(cx);
    }

    pub(crate) fn play_sound(&self, event: SoundEvent, gain: f32, cx: &mut Cx<Act>) {
        if gain <= 0.0 {
            return;
        }
        let fs = cx.service::<FsV1>();
        let pack_id = if self.pack.is_empty() {
            BUILTIN_PACK.to_owned()
        } else {
            self.pack.clone()
        };
        let packs = self.packs.clone();
        cx.run(
            packs::resolve_sound_file(fs, pack_id, packs, event),
            move |path| Act::SoundReady { event, gain, path },
        );
    }

    pub(crate) fn sync_banners_and_timers(&mut self, cx: &mut Cx<Act>) {
        self.seek_window(cx);
        let built = build_banner(&self.stack, cx, false).map(|banner| banner.with_window(self.window));
        let banner = self.stack.first().map(|top| slot_of(top.kind)).zip(built);
        if banner != self.shown_banner {
            if let Some((before, _)) = &self.shown_banner
                && banner.as_ref().is_none_or(|(slot, _)| slot != before)
            {
                cx.hide_banner(before);
            }
            if let Some((slot, next)) = &banner {
                cx.banner(slot, next);
            }
            self.shown_banner = banner;
        }
        let test_banner = build_banner(&self.test_stack, cx, true);
        if test_banner != self.shown_test_banner {
            match &test_banner {
                Some(next) => cx.banner(TEST_BANNER_SLOT, next),
                None => cx.hide_banner(TEST_BANNER_SLOT),
            }
            self.shown_test_banner = test_banner;
        }

        let dwell = NoticeDwell::read(cx);
        set_or_cancel_timer(
            TIMER_DWELL,
            next_deadline(&self.stack, dwell.hover_max_ms),
            cx,
        );
        let remind_s: u64 = cx.setting("agentRemindSeconds");
        set_or_cancel_timer(
            TIMER_REMIND,
            self.reminders.next_due_ms(remind_s.saturating_mul(1_000)),
            cx,
        );
        set_or_cancel_timer(TIMER_IDLE, self.idle.next_due_ms(), cx);
        set_or_cancel_timer(TIMER_TEST, next_deadline(&self.test_stack, 0), cx);
    }

    fn seek_window(&mut self, cx: &mut Cx<Act>) {
        let waiting = self.stack.first().filter(|top| top.kind == AlertKind::Waiting && !top.session.remote);
        let key = waiting.map(|top| top.key.clone()).unwrap_or_default();
        if key == self.sought {
            return;
        }
        (self.window, self.sought) = (0, key.clone());
        let Some(goto) = waiting.map(|top| goto_of(&top.session)) else { return };
        let terminals = cx.service::<TerminalsV1>();
        cx.run(
            async move { terminals.window(Caller::default(), goto).await.ok().flatten() },
            move |window| Act::InWindow(key, window),
        );
    }

    pub(crate) fn jump_to_key(&mut self, key_str: &str, cx: &mut Cx<Act>) {
        if let Some(session) = self
            .sessions
            .iter()
            .find(|s| session_key(s) == key_str)
            .cloned()
        {
            self.mark_seen_session(&session);
        }
        let Some(key) = parse_key(key_str) else {
            return;
        };
        let agents = cx.service::<AgentsV1>();
        cx.run(
            async move { agents.open(Caller::default(), key).await },
            Act::Jumped,
        );
    }

    pub(crate) fn dismiss_one(&mut self, key: &str, to_recent: bool, cx: &mut Cx<Act>) {
        let Some(pos) = self.stack.iter().position(|e| e.key == key) else {
            return;
        };
        let removed = self.stack.remove(pos);
        if to_recent {
            let recent_on: bool = cx.setting("agentNoticeRecentBar");
            let recent_lim: usize = cx.setting("agentNoticeRecentLimit");
            record_recent(
                &mut self.recent,
                &[removed],
                recent_on,
                recent_lim,
                cx.now_ms(),
            );
        }
        self.sync_banners_and_timers(cx);
    }

    pub(crate) fn dismiss_all(&mut self, to_recent: bool, cx: &mut Cx<Act>) {
        if self.stack.is_empty() {
            return;
        }
        let taken: Vec<NoticeEntry> = std::mem::take(&mut self.stack);
        if to_recent {
            let recent_on: bool = cx.setting("agentNoticeRecentBar");
            let recent_lim: usize = cx.setting("agentNoticeRecentLimit");
            record_recent(&mut self.recent, &taken, recent_on, recent_lim, cx.now_ms());
        }
        self.sync_banners_and_timers(cx);
    }

    pub(crate) fn handle_due(&mut self, id: &str, cx: &mut Cx<Act>) {
        let now_ms = cx.now_ms();
        match id {
            TIMER_DWELL => {
                let dwell = NoticeDwell::read(cx);
                let expired = prune_notices(
                    &mut self.stack,
                    &self.sessions,
                    |s| unseen_in(&self.seen, s),
                    now_ms,
                    dwell.hover_max_ms,
                );
                if !expired.is_empty() {
                    let recent_on: bool = cx.setting("agentNoticeRecentBar");
                    let recent_lim: usize = cx.setting("agentNoticeRecentLimit");
                    record_recent(&mut self.recent, &expired, recent_on, recent_lim, now_ms);
                }
                self.sync_banners_and_timers(cx);
            }
            TIMER_REMIND | TIMER_IDLE => {
                let sessions = self.sessions.clone();
                if !sessions.is_empty() {
                    self.receive_sessions(sessions, cx);
                } else {
                    self.sync_banners_and_timers(cx);
                }
            }
            TIMER_TEST => {
                self.test_stack.clear();
                self.sync_banners_and_timers(cx);
            }
            _ => {}
        }
    }

    pub(crate) fn check_front_on_window_change(&mut self, window: Option<u64>, cx: &mut Cx<Act>) {
        if window == self.front_window {
            return;
        }
        self.front_window = window;
        if window.is_none()
            || cx.now_ms().saturating_sub(self.front_checked_ms) < FRONT_CHECK_MS / 4
        {
            return;
        }
        let has_unseen = self
            .sessions
            .iter()
            .any(|s| s.listed && !s.remote && !s.ended && self.is_unseen(s));
        if !has_unseen && self.stack.is_empty() {
            return;
        }
        let candidates: Vec<Goto> = self
            .sessions
            .iter()
            .filter(|s| s.listed && !s.ended && !s.remote)
            .map(goto_of)
            .collect();
        if candidates.is_empty() {
            return;
        }
        let terminals = cx.service::<TerminalsV1>();
        cx.run(
            async move {
                terminals
                    .in_front(Caller::default(), JumpSessions::new(candidates))
                    .await
                    .unwrap_or_default()
            },
            Act::FrontChecked,
        );
    }

    pub(crate) fn try_on_island(&mut self, cx: &mut Cx<Act>) {
        let kinds = self.read_kinds(cx);
        if preview_switched_off(self.preview_event, &kinds, cx).is_some() {
            self.preview_note = Some((cx.t("preview.tryMuted").to_owned(), Tone::Warn));
            return;
        }
        if !self.stack.is_empty() {
            self.preview_note = Some((cx.t("preview.tryBusy").to_owned(), Tone::Warn));
            return;
        }
        self.test_seq = self.test_seq.saturating_add(1);
        let now_ms = cx.now_ms();
        let dwell = NoticeDwell::read(cx);
        let detected = sample_detected(self.preview_event, self.test_seq, now_ms, cx);
        self.test_stack.clear();
        add_notices(
            &mut self.test_stack,
            detected,
            &dwell,
            now_ms,
            false,
            &mut self.order_seq,
        );
        for entry in &mut self.test_stack {
            if matches!(entry.stay, NoticeStay::Handled | NoticeStay::Looked) {
                entry.stay = NoticeStay::Timed(TEST_HANDLED_MS);
                entry.deadline_ms = Some(now_ms.saturating_add(TEST_HANDLED_MS));
            }
        }
        let sound_prefs = SoundPrefs::read(cx);
        let sound_ev = self.preview_event.sound();
        let local_mins = local_minutes_of(self.effective_local_ms(cx));
        if sound_prefs.audible(sound_ev, local_mins) {
            self.play_sound(sound_ev, sound_prefs.gain(), cx);
        }
        let waiting_demo = matches!(
            self.preview_event,
            PreviewEvent::Approval | PreviewEvent::Question
        );
        let msg_key = if waiting_demo {
            "preview.tryShownWait"
        } else {
            "preview.tryShown"
        };
        self.preview_note = Some((cx.t(msg_key).to_owned(), Tone::Good));
        self.sync_banners_and_timers(cx);
    }

    pub(crate) fn handle_sound_form(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else {
            return;
        };
        if row == "pack" {
            if let Some(chosen) = cx.value::<String>() {
                self.pack = chosen;
            }
            return;
        }
        if let Some(ev_name) = row.strip_prefix("audition:") {
            if let Some(ev) = SoundEvent::parse(ev_name) {
                let prefs = SoundPrefs::read(cx);
                let gain = if prefs.volume == 0 { 0.7 } else { prefs.gain() };
                self.play_sound(ev, gain, cx);
            }
            return;
        }
        if row == "import" {
            let Some(folder) = cx.value::<String>().filter(|p| !p.trim().is_empty()) else {
                return;
            };
            let fs = cx.service::<FsV1>();
            let timer = cx.service::<TimerV1>();
            let data_dir = cx.data_dir().to_owned();
            let now_ms = cx.now_ms();
            cx.run(
                packs::import_pack_folder(fs, timer, data_dir, folder, now_ms),
                Act::PackImported,
            );
            return;
        }
        if let Some(pack_id) = row.strip_prefix("open:") {
            if let Some(pack) = self.packs.iter().find(|p| p.id == pack_id) {
                let target = pack.root_dir.clone();
                let shell = cx.service::<ShellIntegrationV1>();
                cx.send(async move { shell.open(Caller::default(), ShellOpen::new(target)).await });
            }
            return;
        }
        if let Some(pack_id) = row.strip_prefix("ask-remove:") {
            self.confirm_remove = Some(pack_id.to_owned());
        }
    }
}

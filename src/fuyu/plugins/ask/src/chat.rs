use fuyu_contracts_ai::ai::{AiV1, Ask as AiAsk, Piece};
use fuyu_contracts_planner::notes::Write as NoteWrite;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::Tone;
use fuyu_plugin::{Cx, Failure, each};
use fuyu_system_base::timer::TimerV1;
use fuyu_system_input::clipboard::Data;
use fuyu_system_input::selection::Selection;

use crate::capture::{
    MAX_SHOT_QUESTION, PendingBlob, ShotSession, ShotSource, ShotStage, lend_picture,
    question_for, screenshot_messages, system_prompt,
};
use crate::conversation::{
    AskFailure, MAX_QUESTION, Turn, TurnState, enqueue, is_too_long, messages_for, note_from,
    question_of, retained_before_next, shift_queued, todo_from, truncate_for_edit, update_queued,
    with_passage,
};
use crate::intake::{ClipboardFound, read_clipboard};
use crate::services::{
    AskBlobV1, AskClipboardV1, AskNotesV1, AskTodosV1, ClipTextWrite, TodoItem,
};
use crate::stop::Stop;
use crate::{Act, AskPlugin, InnerAct, RunningAsk, ServiceState, surface};

impl AskPlugin {
    pub(crate) fn take_prefill(&mut self, text: &str, cx: &mut Cx<Act>) {
        let trimmed = question_of(text);
        if trimmed.is_empty() {
            return;
        }
        if is_too_long(trimmed, MAX_QUESTION) {
            self.passage = trimmed.to_owned();
            self.set_draft(String::new(), cx);
        } else {
            self.passage.clear();
            self.set_draft(trimmed.to_owned(), cx);
        }
    }

    pub(crate) fn submit_current(&mut self, cx: &mut Cx<Act>) {
        if let Some(shot) = &self.shot {
            let ShotStage::Ready(_) = &shot.stage else {
                return;
            };
            if is_too_long(&self.draft, MAX_SHOT_QUESTION) {
                let msg = cx.tf("say.tooLong", &[("n", &MAX_SHOT_QUESTION)]);
                self.flash(msg, Tone::Danger);
                return;
            }
            let fallback = if self.turns.is_empty() && !self.is_busy() {
                cx.t("shot.defaultQuestion").to_owned()
            } else {
                String::new()
            };
            let question = question_for(&self.draft, &fallback);
            if question.is_empty() {
                return;
            }
            if self.is_busy() {
                let qid = self.next_id();
                if enqueue(&mut self.queue, &question, qid) {
                    self.set_draft(String::new(), cx);
                } else {
                    self.flash(cx.t("queue.full").to_owned(), Tone::Warn);
                }
                return;
            }
            self.set_draft(String::new(), cx);
            let base = retained_before_next(&self.turns);
            self.start_ask(question, base, cx);
            return;
        }

        let (combined, _) = with_passage(&self.draft, &self.passage);
        if combined.is_empty() {
            return;
        }
        if is_too_long(&combined, MAX_QUESTION) {
            let msg = cx.tf("say.tooLong", &[("n", &MAX_QUESTION)]);
            self.flash(msg, Tone::Danger);
            return;
        }
        if self.is_busy() {
            let qid = self.next_id();
            if enqueue(&mut self.queue, &combined, qid) {
                self.passage.clear();
                self.set_draft(String::new(), cx);
            } else {
                self.flash(cx.t("queue.full").to_owned(), Tone::Warn);
            }
            return;
        }
        self.passage.clear();
        self.set_draft(String::new(), cx);
        let base = retained_before_next(&self.turns);
        self.start_ask(combined, base, cx);
    }

    pub(crate) fn start_ask(&mut self, question: String, mut base: Vec<Turn>, cx: &mut Cx<Act>) {
        self.cancel_running(cx);
        self.queue_held = false;
        let turn_id = self.next_id();
        let (request, trimmed, lend_blob) = match &self.shot {
            Some(ShotSession {
                stage: ShotStage::Ready(source),
                ..
            }) => {
                let (messages, cut) = screenshot_messages(source, &base, &question);
                let blob = match source {
                    ShotSource::Image { blob } => Some(*blob),
                    ShotSource::Text { .. } => None,
                };
                let ask = AiAsk {
                    messages,
                    system: Some(system_prompt(source)),
                    choice: None,
                };
                (ask, cut, blob)
            }
            _ => {
                let (messages, cut) = messages_for(&base, &question);
                let ask = AiAsk {
                    messages,
                    system: None,
                    choice: None,
                };
                (ask, cut, None)
            }
        };
        base.push(Turn::asking(turn_id, question));
        self.turns = base;
        self.trimmed = trimmed;

        let stop = Stop::default();
        self.running = Some(RunningAsk {
            turn_id,
            stop: stop.clone(),
        });
        self.sync_hold(cx);

        let ai = cx.service::<AiV1>();
        let blobs = cx.service::<AskBlobV1>();
        let handle = cx.handle();
        let (out, handled) = each::<Piece>(move |piece| {
            handle.post(Act::inner(InnerAct::StreamPiece(turn_id, piece)));
        });
        let work = stop.until(async move {
            if let Some(blob) = lend_blob {
                lend_picture(&*blobs, blob).await?;
            }
            ai.ask(Caller::default(), request, out).await?;
            handled.done()
        });
        cx.run(work, move |outcome| {
            Act::inner(InnerAct::StreamFinished(turn_id, outcome))
        });
    }

    pub(crate) fn on_stream_piece(&mut self, turn_id: u64, piece: Piece) {
        if self.running.as_ref().map(|run| run.turn_id) != Some(turn_id) {
            return;
        }
        match piece {
            Piece::From { engine, local } => {
                if let Some(shot) = &mut self.shot {
                    shot.local = Some(local);
                }
                self.service = ServiceState::Ready { engine, local };
            }
            Piece::Text { text } => {
                if let Some(turn) = self.turns.iter_mut().find(|turn| turn.id == turn_id) {
                    turn.push_piece(&text);
                }
            }
        }
    }

    pub(crate) fn on_stream_finished(
        &mut self,
        turn_id: u64,
        outcome: Option<Result<(), Failure>>,
        cx: &mut Cx<Act>,
    ) {
        if self.running.as_ref().map(|run| run.turn_id) != Some(turn_id) {
            return;
        }
        self.running = None;
        self.sync_hold(cx);
        let Some(result) = outcome else {
            return;
        };
        match result {
            Ok(()) => {
                if let Some(turn) = self.turns.iter_mut().find(|turn| turn.id == turn_id) {
                    turn.state = TurnState::Done;
                }
                if let Some(next) = shift_queued(&mut self.queue, self.editing_queued) {
                    let base = retained_before_next(&self.turns);
                    self.start_ask(next.text, base, cx);
                } else {
                    self.queue_held = !self.queue.is_empty();
                }
            }
            Err(failure) => {
                let classified = AskFailure::of(&failure);
                if matches!(
                    classified,
                    AskFailure::NotConfigured | AskFailure::Setup(_) | AskFailure::AiOff
                ) {
                    self.service = ServiceState::Broken(classified.clone());
                }
                if let Some(turn) = self.turns.iter_mut().find(|turn| turn.id == turn_id) {
                    turn.state = TurnState::Failed;
                    turn.failure = Some(classified);
                }
            }
        }
    }

    pub(crate) fn flush_held_queue_if_ready(&mut self, cx: &mut Cx<Act>) {
        if !self.queue_held || self.is_busy() {
            return;
        }
        if let Some(next) = shift_queued(&mut self.queue, self.editing_queued) {
            self.queue_held = false;
            let base = retained_before_next(&self.turns);
            self.start_ask(next.text, base, cx);
        } else {
            self.queue_held = !self.queue.is_empty();
        }
    }

    pub(crate) fn commit_turn_edit(&mut self, turn_id: u64, typed: String, cx: &mut Cx<Act>) {
        let limit = if self.shot.is_some() {
            MAX_SHOT_QUESTION
        } else {
            MAX_QUESTION
        };
        let question = question_of(&typed);
        if question.is_empty() {
            return;
        }
        if is_too_long(question, limit) {
            let msg = cx.tf("say.tooLong", &[("n", &limit)]);
            self.flash(msg, Tone::Danger);
            return;
        }
        if !self.turns.iter().any(|turn| turn.id == turn_id) {
            return;
        }
        let base = truncate_for_edit(&self.turns, turn_id);
        self.editing_turn = None;
        self.turn_draft.clear();
        self.start_ask(question.to_owned(), base, cx);
    }

    pub(crate) fn try_save_queued_edit(&mut self, id: u64, typed: &str, cx: &mut Cx<Act>) -> bool {
        let limit = if self.shot.is_some() {
            MAX_SHOT_QUESTION
        } else {
            MAX_QUESTION
        };
        if is_too_long(typed, limit) {
            let msg = cx.tf("say.tooLong", &[("n", &limit)]);
            self.flash(msg, Tone::Danger);
            return false;
        }
        update_queued(&mut self.queue, id, typed);
        true
    }

    pub(crate) fn save_todo(&mut self, turn_id: u64, cx: &mut Cx<Act>) {
        let Some(turn) = self.turns.iter().find(|turn| turn.id == turn_id) else {
            return;
        };
        let Some((title, note)) = todo_from(&turn.answer) else {
            return;
        };
        let todos = cx.service::<AskTodosV1>();
        let request = TodoItem {
            title,
            note,
            source: Some("ask".to_owned()),
        };
        cx.run(
            async move { todos.add(Caller::default(), request).await.map(drop) },
            |res| Act::inner(InnerAct::TodoSaved(res)),
        );
    }

    pub(crate) fn save_note(&mut self, turn_id: u64, cx: &mut Cx<Act>) {
        let Some(turn) = self.turns.iter().find(|turn| turn.id == turn_id) else {
            return;
        };
        let line = note_from(&turn.question, &turn.answer);
        let notes = cx.service::<AskNotesV1>();
        let request = NoteWrite {
            note: None,
            append: Some(line),
        };
        cx.run(
            async move { notes.set(Caller::default(), request).await.map(drop) },
            |res| Act::inner(InnerAct::NoteSaved(res)),
        );
    }

    pub(crate) fn copy_answer(&mut self, turn_id: u64, cx: &mut Cx<Act>) {
        let Some(turn) = self.turns.iter().find(|turn| turn.id == turn_id) else {
            return;
        };
        let answer = turn.answer.clone();
        let clipboard = cx.service::<AskClipboardV1>();
        let write = ClipTextWrite {
            text: Some(Data::Inline(answer)),
            unrecorded: false,
        };
        cx.run(
            async move { clipboard.write(Caller::default(), write).await },
            move |res| Act::inner(InnerAct::Copied(turn_id, res)),
        );
    }

    pub(crate) fn read_clipboard_into(&self, by_hand: bool, cx: &mut Cx<Act>) {
        let clipboard = cx.service::<AskClipboardV1>();
        let blobs = cx.service::<AskBlobV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(
            async move { read_clipboard(clipboard, blobs, timer, by_hand).await },
            move |found| Act::inner(InnerAct::ClipboardRead(by_hand, found)),
        );
    }

    pub(crate) fn on_clipboard_read(
        &mut self,
        by_hand: bool,
        found: ClipboardFound,
        cx: &mut Cx<Act>,
    ) {
        if !cx.is_visible(&surface()) {
            if let ClipboardFound::Picture(blob) = found {
                Self::release_blob(blob, cx);
            }
            return;
        }
        match found {
            ClipboardFound::Text(text) => {
                if !by_hand
                    && (!self.draft.is_empty()
                        || !self.passage.is_empty()
                        || !self.turns.is_empty()
                        || self.shot.is_some())
                {
                    return;
                }
                self.take_prefill(&text, cx);
            }
            ClipboardFound::Picture(blob) => {
                self.begin_shot(
                    PendingBlob {
                        id: blob,
                        jpeg_ready: false,
                    },
                    cx,
                );
            }
            ClipboardFound::Empty if by_hand => {
                self.flash(cx.t("say.emptyClipboard").to_owned(), Tone::Warn);
            }
            ClipboardFound::Empty | ClipboardFound::Skipped => {}
        }
    }

    pub(crate) fn on_selection_command(&mut self, selection: Selection, cx: &mut Cx<Act>) {
        Self::open_island(cx);
        match selection {
            Selection::Text { text, .. } => {
                if text.trim().is_empty() {
                    self.flash(cx.t("say.nothingSelected").to_owned(), Tone::Warn);
                } else {
                    self.take_prefill(&text, cx);
                }
            }
            Selection::Nothing => {
                self.flash(cx.t("say.nothingSelected").to_owned(), Tone::Warn);
            }
            Selection::Elevated => {
                self.flash(cx.t("say.elevated").to_owned(), Tone::Warn);
            }
            Selection::Unsaved => {
                self.flash(cx.t("say.unsaved").to_owned(), Tone::Warn);
            }
            Selection::Unpermitted => {
                self.flash(cx.t("say.unpermitted").to_owned(), Tone::Warn);
            }
            Selection::Busy => {}
        }
    }
}

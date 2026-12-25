pub mod capture;
mod chat;
pub mod conversation;
pub mod grapheme;
pub mod intake;
mod page;
mod serve;
mod services;
mod shot;
mod stop;

use std::sync::Arc;

use fuyu_contracts_ai::ai::{AiV1, Piece, Status, Which};
use fuyu_contracts_ai::ask::{AskV1, MAX_TEXT};
use fuyu_contracts_capture::actions::{Run as ActionRun, ScreenshotActionsV1};
use fuyu_contracts_island::{Hold, Open as IslandOpen, Settings};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::view::Tone;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts};
use fuyu_system_base::blob::Id as BlobId;
use fuyu_system_base::timer::TimerV1;
use fuyu_system_input::selection::Selection;
use serde::{Deserialize, Serialize};

use crate::capture::{
    ActionOutcome, OcrOutcome, PendingBlob, SERVICES_ID, ScreenPicker, ShotSession, ShotStage,
    remember_consent,
};
use crate::conversation::{
    AskFailure, Queued, Turn, remove_queued, retained_before_next,
};
use crate::intake::{ClipboardFound, LegacyAsk, fetch_legacy};
use crate::grapheme::cut_whole;
use crate::serve::Server;
use crate::services::{AskBlobV1, AskIslandV1, AskLegacyV1, AskScreenPickV1, SlimPicked};
use crate::stop::Stop;

pub const PAGE: &str = "main";
pub const INPUT: &str = "question";
const JUST_OPENED_MS: u64 = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ServiceState {
    #[default]
    Unknown,
    Ready {
        engine: String,
        local: bool,
    },
    Broken(AskFailure),
}

pub struct RunningAsk {
    pub turn_id: u64,
    pub stop: Stop,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub id: u64,
    pub text: String,
    pub tone: Tone,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AskPlugin {
    pub consented: Vec<String>,
    pub custom_host: String,
    pub imported: bool,
    #[serde(skip)]
    pub draft: String,
    #[serde(skip)]
    pub passage: String,
    #[serde(skip)]
    pub turns: Vec<Turn>,
    #[serde(skip)]
    pub queue: Vec<Queued>,
    #[serde(skip)]
    pub trimmed: bool,
    #[serde(skip)]
    pub service: ServiceState,
    #[serde(skip)]
    pub shot: Option<ShotSession>,
    #[serde(skip)]
    pub(crate) picking: ScreenPicker,
    #[serde(skip)]
    pub(crate) running: Option<RunningAsk>,
    #[serde(skip)]
    pub(crate) editing_turn: Option<u64>,
    #[serde(skip)]
    pub(crate) turn_draft: String,
    #[serde(skip)]
    pub(crate) editing_queued: Option<u64>,
    #[serde(skip)]
    pub(crate) queued_draft: String,
    #[serde(skip)]
    pub(crate) queue_held: bool,
    #[serde(skip)]
    holding_island: bool,
    #[serde(skip)]
    opened_at: u64,
    #[serde(skip)]
    seq: u64,
    #[serde(skip)]
    status_seq: u64,
    #[serde(skip)]
    pub(crate) notice: Option<Notice>,
}

pub enum InnerAct {
    AiChanged,
    Handed(String),
    StatusChecked(u64, Result<Status, Failure>),
    StreamPiece(u64, Piece),
    StreamFinished(u64, Option<Result<(), Failure>>),
    TodoSaved(Result<(), Failure>),
    NoteSaved(Result<(), Failure>),
    Copied(u64, Result<(), Failure>),
    SettingsOpened(Result<(), Failure>),
    ClipboardRead(bool, ClipboardFound),
    LegacyLoaded(Result<Option<LegacyAsk>, Failure>),
    OfferScreenshotActions,
    RunScreenshotAction(ActionRun),
    ActionPrepared(u64, ActionOutcome),
    PickOpened(Result<u64, Failure>),
    ScreenPicked(SlimPicked),
    ShotStatus(u64, Result<Status, Failure>),
    ShotImageReady(u64, Result<u64, (PendingBlob, Failure)>),
    ShotOcrDone(u64, OcrOutcome),
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Typed,
    Submit,
    SendClicked,
    PastedPictures,
    Paste,
    PickScreen,
    Restart,
    ClearPassage,
    ClearShot,
    AllowShotImage,
    ShotTextOnly,
    PresetTable,
    PresetLatex,
    OpenSettings,
    ResetConsents,
    SaveTodo(u64),
    SaveNote(u64),
    Copy(u64),
    StartTurnEdit(u64),
    EditTurnTyped,
    CommitTurnEdit(u64),
    CancelTurnEdit,
    StartQueuedEdit(u64),
    EditQueuedTyped,
    CommitQueuedEdit(u64),
    CancelQueuedEdit,
    CancelEdits,
    RemoveQueued(u64),
    SendQueuedNow(u64),
    NoticeGone(u64),
    #[serde(skip)]
    Inner(Box<InnerAct>),
}

impl Act {
    pub(crate) fn inner(inner: InnerAct) -> Self {
        Self::Inner(Box::new(inner))
    }
}

pub fn surface() -> Surface {
    Surface::page(PAGE)
}

impl AskPlugin {
    pub(crate) fn next_id(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    pub fn source_local(&self) -> Option<bool> {
        if let Some(shot) = &self.shot
            && shot.local.is_some()
        {
            return shot.local;
        }
        match &self.service {
            ServiceState::Ready { local, .. } => Some(*local),
            _ => None,
        }
    }

    pub(crate) fn flash(&mut self, text: impl Into<String>, tone: Tone) {
        let id = self.next_id();
        self.notice = Some(Notice {
            id,
            text: text.into(),
            tone,
        });
    }

    pub(crate) fn set_draft(&mut self, value: String, cx: &mut Cx<Act>) {
        self.draft = value;
        let edit = if self.draft.is_empty() {
            Edit::Clear
        } else {
            Edit::Set(self.draft.clone())
        };
        cx.edit(&surface(), INPUT, edit);
    }

    pub(crate) fn sync_hold(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.is_busy() && cx.setting::<bool>("keepOpenWhileAsking");
        if wanted == self.holding_island {
            return;
        }
        self.holding_island = wanted;
        let island = cx.service::<AskIslandV1>();
        cx.send(async move {
            island
                .hold(
                    Caller::default(),
                    Hold {
                        page: PAGE.to_owned(),
                        held: wanted,
                    },
                )
                .await
        });
    }

    pub(crate) fn cancel_running(&mut self, cx: &mut Cx<Act>) {
        if let Some(running) = self.running.take() {
            running.stop.stop();
        }
        self.sync_hold(cx);
    }

    pub(crate) fn release_blob(blob: u64, cx: &mut Cx<Act>) {
        let blobs = cx.service::<AskBlobV1>();
        cx.send(async move { blobs.release(Caller::default(), BlobId { id: blob }).await.map(drop) });
    }

    pub(crate) fn drop_shot_session(&mut self, cx: &mut Cx<Act>) {
        if let Some(shot) = self.shot.take()
            && let Some(blob) = shot.held_blob()
        {
            Self::release_blob(blob, cx);
        }
    }

    pub(crate) fn reset_session(&mut self, clear_input: bool, cx: &mut Cx<Act>) {
        self.cancel_running(cx);
        self.drop_shot_session(cx);
        self.turns.clear();
        self.queue.clear();
        self.trimmed = false;
        self.editing_turn = None;
        self.turn_draft.clear();
        self.editing_queued = None;
        self.queued_draft.clear();
        self.queue_held = false;
        self.notice = None;
        if clear_input {
            self.passage.clear();
            if !self.draft.is_empty() {
                self.set_draft(String::new(), cx);
            }
        }
    }

    pub(crate) fn check_status(&mut self, cx: &mut Cx<Act>) {
        self.status_seq += 1;
        let seq = self.status_seq;
        let ai = cx.service::<AiV1>();
        cx.run(
            async move { ai.status(Caller::default(), Which::default()).await },
            move |res| Act::inner(InnerAct::StatusChecked(seq, res)),
        );
    }

    pub(crate) fn open_island(cx: &mut Cx<Act>) {
        let island = cx.service::<AskIslandV1>();
        cx.send(async move {
            island
                .open(
                    Caller::default(),
                    IslandOpen {
                        page: PAGE.to_owned(),
                    },
                )
                .await
        });
    }

    pub(crate) fn fold_island(cx: &mut Cx<Act>) {
        let island = cx.service::<AskIslandV1>();
        cx.send(async move { island.close(Caller::default(), ()).await });
    }

    fn on_inner(&mut self, inner: InnerAct, cx: &mut Cx<Act>) {
        match inner {
            InnerAct::Handed(text) => {
                Self::open_island(cx);
                if !text.trim().is_empty() {
                    self.take_prefill(cut_whole(&text, MAX_TEXT), cx);
                }
            }
            InnerAct::AiChanged => {
                self.check_status(cx);
                if let Some(shot) = &self.shot
                    && matches!(shot.stage, ShotStage::Setup(_))
                {
                    self.drop_shot_session(cx);
                }
            }
            InnerAct::StatusChecked(seq, result) => {
                if seq != self.status_seq {
                    return;
                }
                self.service = match result {
                    Ok(status) => match AskFailure::from_status(&status) {
                        None => ServiceState::Ready {
                            engine: status.engine,
                            local: status.local,
                        },
                        Some(problem) => ServiceState::Broken(problem),
                    },
                    Err(failure) => ServiceState::Broken(AskFailure::of(&failure)),
                };
            }
            InnerAct::StreamPiece(turn_id, piece) => self.on_stream_piece(turn_id, piece),
            InnerAct::StreamFinished(turn_id, outcome) => {
                self.on_stream_finished(turn_id, outcome, cx);
            }
            InnerAct::TodoSaved(Ok(())) => {
                self.flash(cx.t("page.savedTodo").to_owned(), Tone::Good);
            }
            InnerAct::TodoSaved(Err(failure)) => {
                let text = if failure.is(Failure::NOT_READY) {
                    cx.t("say.todosOff").to_owned()
                } else if failure.message.trim().is_empty() {
                    cx.t("say.failed").to_owned()
                } else {
                    failure.message
                };
                self.flash(text, Tone::Danger);
            }
            InnerAct::NoteSaved(Ok(())) => {
                self.flash(cx.t("page.savedNote").to_owned(), Tone::Good);
            }
            InnerAct::NoteSaved(Err(failure)) => {
                let text = if failure.is(Failure::NOT_READY) {
                    cx.t("say.notesOff").to_owned()
                } else if failure.message.trim().is_empty() {
                    cx.t("say.failed").to_owned()
                } else {
                    failure.message
                };
                self.flash(text, Tone::Danger);
            }
            InnerAct::Copied(turn_id, Ok(())) => {
                if let Some(turn) = self.turns.iter_mut().find(|turn| turn.id == turn_id) {
                    turn.copied = true;
                }
                self.flash(cx.t("page.copied").to_owned(), Tone::Good);
            }
            InnerAct::Copied(_, Err(failure)) => {
                let text = if failure.message.trim().is_empty() {
                    cx.t("say.copyFailed").to_owned()
                } else {
                    failure.message
                };
                self.flash(text, Tone::Danger);
            }
            InnerAct::SettingsOpened(Ok(())) => {}
            InnerAct::SettingsOpened(Err(_)) => {
                self.flash(cx.t("setup.noSettings").to_owned(), Tone::Warn);
            }
            InnerAct::ClipboardRead(by_hand, found) => {
                self.on_clipboard_read(by_hand, found, cx);
            }
            InnerAct::LegacyLoaded(Ok(Some(legacy))) => {
                for key in legacy.consented {
                    remember_consent(&mut self.consented, &key);
                }
                if self.custom_host.is_empty() && !legacy.custom_host.is_empty() {
                    self.custom_host = legacy.custom_host;
                }
                self.imported = true;
            }
            InnerAct::LegacyLoaded(Ok(None) | Err(_)) => {}
            InnerAct::OfferScreenshotActions => Self::offer_screenshot_actions(cx),
            InnerAct::RunScreenshotAction(run) => self.on_run_screenshot_action(run, cx),
            InnerAct::ActionPrepared(shot_id, outcome) => {
                self.on_action_prepared(shot_id, outcome, cx);
            }
            InnerAct::PickOpened(opened) => self.on_pick_opened(opened, cx),
            InnerAct::ScreenPicked(picked) => self.on_screen_picked(picked, cx),
            InnerAct::ShotStatus(shot_id, status) => self.on_shot_status(shot_id, status, cx),
            InnerAct::ShotImageReady(shot_id, result) => {
                self.on_shot_image_ready(shot_id, result, cx);
            }
            InnerAct::ShotOcrDone(shot_id, outcome) => self.on_shot_ocr_done(shot_id, outcome),
        }
    }
}

impl Plugin for AskPlugin {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.provide::<AskV1>(Arc::new(Server(cx.handle())));
        cx.watch(AiV1::changed(), (), |()| Act::inner(InnerAct::AiChanged));
        cx.watch(AskScreenPickV1::picked(), (), |picked| {
            Act::inner(InnerAct::ScreenPicked(picked))
        });
        cx.watch(ScreenshotActionsV1::wanted(), (), |()| {
            Act::inner(InnerAct::OfferScreenshotActions)
        });
        cx.watch(ScreenshotActionsV1::run(), (), |run| {
            Act::inner(InnerAct::RunScreenshotAction(run))
        });
        Self::offer_screenshot_actions(cx);
        self.check_status(cx);
        if !self.imported {
            let legacy = cx.service::<AskLegacyV1>();
            let timer = cx.service::<TimerV1>();
            cx.run(fetch_legacy(legacy, timer), |res| {
                Act::inner(InnerAct::LegacyLoaded(res))
            });
        }
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.id != PAGE {
            return fuyu_plugin::view::column(Vec::<Node>::new()).into();
        }
        self.page(env.frame().width, env)
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.id != PAGE {
            return;
        }
        if visible {
            self.opened_at = cx.now_ms();
            self.check_status(cx);
            if cx.setting::<bool>("pasteClipboardOnOpen")
                && self.draft.is_empty()
                && self.passage.is_empty()
                && self.turns.is_empty()
                && self.shot.is_none()
            {
                self.read_clipboard_into(false, cx);
            }
        } else if !self.picking.opening && self.picking.session.is_none() {
            self.reset_session(true, cx);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.sync_hold(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "open" => {
                if cx.is_visible(&surface())
                    && cx.now_ms().saturating_sub(self.opened_at) > JUST_OPENED_MS
                {
                    Self::fold_island(cx);
                }
            }
            "selection" => {
                let selection = cx.value::<Selection>().unwrap_or(Selection::Nothing);
                self.on_selection_command(selection, cx);
            }
            "screenshot" => self.pick_screen(cx),
            _ => {}
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.reset_session(true, cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Typed => {
                self.draft = cx.value().unwrap_or_default();
            }
            Act::Submit => {
                self.draft = cx.value().unwrap_or_default();
                self.submit_current(cx);
            }
            Act::SendClicked => self.submit_current(cx),
            Act::PastedPictures => {
                let ids: Vec<u64> = cx.value().unwrap_or_default();
                if let Some((&first, rest)) = ids.split_first() {
                    for &extra in rest {
                        Self::release_blob(extra, cx);
                    }
                    self.begin_shot(
                        PendingBlob {
                            id: first,
                            jpeg_ready: false,
                        },
                        cx,
                    );
                }
            }
            Act::Paste => self.read_clipboard_into(true, cx),
            Act::PickScreen => self.pick_screen(cx),
            Act::Restart => {
                self.reset_session(true, cx);
                self.check_status(cx);
            }
            Act::ClearPassage => self.passage.clear(),
            Act::ClearShot => {
                self.reset_session(false, cx);
                self.check_status(cx);
            }
            Act::AllowShotImage => self.allow_shot_image(cx),
            Act::ShotTextOnly => self.shot_text_only(cx),
            Act::PresetTable => self.ask_preset("shot.presetTableQuestion", cx),
            Act::PresetLatex => self.ask_preset("shot.presetLatexQuestion", cx),
            Act::OpenSettings => {
                let island = cx.service::<AskIslandV1>();
                let target = Settings {
                    plugin: SERVICES_ID.to_owned(),
                };
                cx.run(
                    async move { island.settings(Caller::default(), target).await },
                    |res| Act::inner(InnerAct::SettingsOpened(res)),
                );
            }
            Act::ResetConsents => {
                self.consented.clear();
                self.flash(cx.t("page.consentsReset").to_owned(), Tone::Good);
            }
            Act::SaveTodo(turn_id) => self.save_todo(turn_id, cx),
            Act::SaveNote(turn_id) => self.save_note(turn_id, cx),
            Act::Copy(turn_id) => self.copy_answer(turn_id, cx),
            Act::StartTurnEdit(turn_id) => {
                if let Some(turn) = self.turns.iter().find(|turn| turn.id == turn_id) {
                    self.editing_turn = Some(turn_id);
                    self.turn_draft.clone_from(&turn.question);
                }
            }
            Act::EditTurnTyped => {
                self.turn_draft = cx.value().unwrap_or_default();
            }
            Act::CommitTurnEdit(turn_id) => {
                let typed = cx
                    .value::<String>()
                    .unwrap_or_else(|| self.turn_draft.clone());
                self.commit_turn_edit(turn_id, typed, cx);
            }
            Act::CancelTurnEdit => {
                self.editing_turn = None;
                self.turn_draft.clear();
            }
            Act::StartQueuedEdit(id) => {
                if let Some(prev) = self.editing_queued
                    && prev != id
                    && self.queue.iter().any(|item| item.id == prev)
                {
                    let draft = self.queued_draft.clone();
                    if !self.try_save_queued_edit(prev, &draft, cx) {
                        return;
                    }
                }
                if let Some(item) = self.queue.iter().find(|item| item.id == id) {
                    self.editing_queued = Some(id);
                    self.queued_draft.clone_from(&item.text);
                    self.flush_held_queue_if_ready(cx);
                }
            }
            Act::EditQueuedTyped => {
                self.queued_draft = cx.value().unwrap_or_default();
            }
            Act::CommitQueuedEdit(id) => {
                let typed = cx
                    .value::<String>()
                    .unwrap_or_else(|| self.queued_draft.clone());
                if self.try_save_queued_edit(id, &typed, cx) {
                    self.editing_queued = None;
                    self.queued_draft.clear();
                    self.flush_held_queue_if_ready(cx);
                }
            }
            Act::CancelEdits => {
                self.editing_turn = None;
                self.turn_draft.clear();
                self.editing_queued = None;
                self.queued_draft.clear();
                self.flush_held_queue_if_ready(cx);
            }
            Act::CancelQueuedEdit => {
                self.editing_queued = None;
                self.queued_draft.clear();
                self.flush_held_queue_if_ready(cx);
            }
            Act::RemoveQueued(id) => {
                remove_queued(&mut self.queue, id);
                if self.editing_queued == Some(id) {
                    self.editing_queued = None;
                    self.queued_draft.clear();
                }
                self.flush_held_queue_if_ready(cx);
            }
            Act::SendQueuedNow(id) => {
                if !self.is_busy()
                    && let Some(item) = remove_queued(&mut self.queue, id)
                {
                    if self.editing_queued == Some(id) {
                        self.editing_queued = None;
                        self.queued_draft.clear();
                    }
                    let base = retained_before_next(&self.turns);
                    self.start_ask(item.text, base, cx);
                }
            }
            Act::NoticeGone(id) => {
                if self.notice.as_ref().map(|note| note.id) == Some(id) {
                    self.notice = None;
                }
            }
            Act::Inner(inner) => self.on_inner(*inner, cx),
        }
    }
}

fuyu_plugin::export!(AskPlugin);

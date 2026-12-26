use std::sync::Arc;

use fuyu_contracts_ai::ai::{Ai, Format as AiFormat, Message, Picture, Role, Status, Which};
use fuyu_contracts_capture::actions::{
    Action, Actions, Place, Ran, Run as ActionRun, ScreenshotActions,
};
use fuyu_contracts_island::Open as IslandOpen;
use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Id as BlobId, Lend};
use fuyu_system_capture::pick::{Finish, Then};
use fuyu_system_image::Code as ImageCode;
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format as ImageFormat, Output, Probe, Resize};
use fuyu_system_image::ocr::{Look, Recognized};

use crate::PAGE;
use crate::conversation::{AskFailure, Turn, TurnState};
use crate::grapheme::{char_count, cut_whole};
use crate::services::{
    AskBlob, AskImage, AskIsland, AskOcr, AskScreenPick, JpegRun, PickedShot, QuickPickOpen,
    ResizeStep,
};

pub const PLUGIN_ID: &str = "@fuyu/ask";
pub const SERVICES_ID: &str = "@fuyu/ai-services";
pub const ACTION_ID: &str = "ask";
pub const MAX_SCREENSHOT_TEXT: usize = 8_000;
pub const MAX_IMAGE_SIDE: u32 = 1_600;
pub const MAX_SHOT_QUESTION: usize = 2_000;
pub const MAX_SHOT_TURNS: usize = 8;
pub const MAX_SHOT_CHARS: usize = 19_000;
pub const MAX_CONSENTS: usize = 32;
pub const JPEG_QUALITY: u8 = 85;
pub const LOAN_SECONDS: u32 = 360;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShotSource {
    Image { blob: u64 },
    Text { text: String, chars: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingBlob {
    pub id: u64,
    pub jpeg_ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShotStage {
    Checking {
        pending: Option<PendingBlob>,
    },
    Consent {
        pending: PendingBlob,
        engine: String,
        host: Option<String>,
        key: String,
    },
    Reading {
        pending: PendingBlob,
    },
    Setup(AskFailure),
    Nothing,
    Unreadable {
        no_language: bool,
        detail: String,
    },
    Ready(ShotSource),
}

#[derive(Clone, Debug)]
pub struct ShotSession {
    pub id: u64,
    pub stage: ShotStage,
    pub local: Option<bool>,
}

impl ShotSession {
    pub fn held_blob(&self) -> Option<u64> {
        match &self.stage {
            ShotStage::Checking { pending } => pending.as_ref().map(|item| item.id),
            ShotStage::Consent { pending, .. } | ShotStage::Reading { pending } => Some(pending.id),
            ShotStage::Ready(ShotSource::Image { blob }) => Some(*blob),
            ShotStage::Ready(ShotSource::Text { .. })
            | ShotStage::Setup(_)
            | ShotStage::Nothing
            | ShotStage::Unreadable { .. } => None,
        }
    }
}

#[derive(Default)]
pub struct ScreenPicker {
    pub opening: bool,
    pub session: Option<u64>,
}

pub enum ActionOutcome {
    Prepared {
        blob: u64,
        status: Result<Status, Failure>,
    },
    Failed,
}

pub enum OcrOutcome {
    Text { text: String, chars: usize },
    Empty,
    NoLanguage,
    Failed(String),
}

pub fn fit_within(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max_side || longest == 0 {
        return (width.max(1), height.max(1));
    }
    let scale = |side: u32| -> u32 {
        let num = u64::from(side) * u64::from(max_side) + u64::from(longest) / 2;
        let scaled = num / u64::from(longest);
        u32::try_from(scaled).unwrap_or(max_side).max(1)
    };
    (scale(width), scale(height))
}

pub fn host_of(address: &str) -> String {
    let trimmed = address.trim();
    let after_scheme = trimmed
        .split_once("://")
        .map_or(trimmed, |(_, rest)| rest);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, rest)| rest)
        .trim();
    host.to_ascii_lowercase()
}

pub fn consent_key(engine: &str, custom_base_url: &str) -> String {
    if engine == "custom" {
        let host = host_of(custom_base_url);
        if host.is_empty() {
            "custom".to_owned()
        } else {
            format!("custom:{host}")
        }
    } else {
        engine.to_owned()
    }
}

pub fn needs_image_consent(
    pictures: bool,
    local: bool,
    key: &str,
    consented: &[String],
) -> bool {
    pictures && !local && !consented.iter().any(|entry| entry == key)
}

pub fn remember_consent(consented: &mut Vec<String>, key: &str) {
    let trimmed = key.trim();
    if trimmed.is_empty() || trimmed.len() > 300 {
        return;
    }
    consented.retain(|entry| entry != trimmed);
    consented.push(trimmed.to_owned());
    if consented.len() > MAX_CONSENTS {
        let drop_count = consented.len() - MAX_CONSENTS;
        consented.drain(0..drop_count);
    }
}

pub fn system_prompt(source: &ShotSource) -> String {
    let what = match source {
        ShotSource::Image { .. } => {
            "The picture in the first message is the part of the screen they selected."
        }
        ShotSource::Text { .. } => {
            "The first message holds, between <screenshot-text> tags, the text read from the part of the screen they selected on their computer; it may have misread characters or lines out of order, and you cannot see the picture."
        }
    };
    format!(
        "The user took a screenshot and is asking about it. {what} Answer in the language of the user's question, briefly and to the point, using Markdown when it helps."
    )
}

pub fn opening_message(source: &ShotSource, question: &str) -> Message {
    match source {
        ShotSource::Image { blob } => Message {
            role: Role::User,
            text: question.to_owned(),
            pictures: vec![Picture {
                blob: *blob,
                format: AiFormat::Jpeg,
            }],
        },
        ShotSource::Text { text, .. } => {
            Message::user(format!("<screenshot-text>\n{text}\n</screenshot-text>\n\n{question}"))
        }
    }
}

pub fn screenshot_messages(
    source: &ShotSource,
    turns: &[Turn],
    question: &str,
) -> (Vec<Message>, bool) {
    let done: Vec<&Turn> = turns
        .iter()
        .filter(|turn| turn.state == TurnState::Done && !turn.answer.trim().is_empty())
        .collect();
    let base = opening_message(source, question);
    let mut room = MAX_SHOT_CHARS.saturating_sub(char_count(&base.text));
    let Some((&opener, rest)) = done.split_first() else {
        return (vec![base], false);
    };
    let mut fits = |turn: &Turn| -> bool {
        let size = char_count(&turn.question) + char_count(&turn.answer);
        if size > room {
            return false;
        }
        room -= size;
        true
    };
    let opener_kept = fits(opener);
    let tail_start = rest.len().saturating_sub(MAX_SHOT_TURNS - 1);
    let mut kept: Vec<&Turn> = Vec::new();
    for &turn in rest[tail_start..].iter().rev() {
        if !fits(turn) {
            break;
        }
        kept.push(turn);
    }
    kept.reverse();
    let trimmed = !opener_kept || kept.len() < rest.len();
    let first = if opener_kept {
        Some(opener)
    } else if !kept.is_empty() {
        Some(kept.remove(0))
    } else {
        None
    };
    let Some(first) = first else {
        return (vec![base], trimmed);
    };
    let mut messages = Vec::with_capacity(2 + kept.len() * 2 + 1);
    messages.push(opening_message(source, &first.question));
    messages.push(Message::assistant(first.answer.clone()));
    for turn in kept {
        messages.push(Message::user(turn.question.clone()));
        messages.push(Message::assistant(turn.answer.clone()));
    }
    messages.push(Message::user(question));
    (messages, trimmed)
}

pub fn question_for(typed: &str, default_first: &str) -> String {
    let chosen = if typed.trim().is_empty() {
        default_first.trim()
    } else {
        typed.trim()
    };
    cut_whole(chosen, MAX_SHOT_QUESTION).to_owned()
}

pub fn screenshot_text_of(recognized: &Recognized) -> String {
    let raw = if !recognized.text.trim().is_empty() {
        recognized
            .text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        recognized
            .paragraphs
            .iter()
            .flat_map(|paragraph| {
                if paragraph.lines.is_empty() {
                    vec![paragraph.text.trim()]
                } else {
                    paragraph.lines.iter().map(|line| line.text.trim()).collect()
                }
            })
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    };
    cut_whole(&raw, MAX_SCREENSHOT_TEXT).to_owned()
}

pub fn toolbar_actions(title: String) -> Actions {
    Actions {
        actions: vec![Action {
            id: ACTION_ID.to_owned(),
            title,
            icon: "message-circle-question".to_owned(),
            order: 20,
            places: vec![Place::Toolbar, Place::Card, Place::History],
            key: String::new(),
            reads_text: false,
        }],
    }
}

pub(crate) async fn encode_source_to_jpeg(
    image: &dyn AskImage,
    source: Source,
) -> Result<u64, Failure> {
    let info = image
        .info(Caller::default(), Probe { source: source.clone() })
        .await?;
    let (width, height) = fit_within(info.width, info.height, MAX_IMAGE_SIDE);
    let mut steps = Vec::new();
    if width != info.width || height != info.height {
        steps.push(ResizeStep::Resize(Resize {
            width: Some(width),
            height: Some(height),
            stretch: false,
        }));
    }
    let made = image
        .run(
            Caller::default(),
            JpegRun {
                source,
                steps,
                format: Some(ImageFormat::Jpeg),
                quality: Some(JPEG_QUALITY),
                output: Output::Blob,
            },
        )
        .await?;
    made.blob
        .ok_or_else(|| Failure::new(Failure::BAD_RESULT, "missing encoded blob"))
}

pub(crate) async fn prepare_blob_image(
    image: Arc<dyn AskImage>,
    blobs: Arc<dyn AskBlob>,
    pending: PendingBlob,
) -> Result<u64, (PendingBlob, Failure)> {
    if pending.jpeg_ready {
        return Ok(pending.id);
    }
    match encode_source_to_jpeg(&*image, Source::Blob(pending.id)).await {
        Ok(jpeg) => {
            let _ = blobs.release(Caller::default(), BlobId { id: pending.id }).await;
            Ok(jpeg)
        }
        Err(failure) => Err((pending, failure)),
    }
}

pub(crate) async fn read_blob_text(
    ocr: Arc<dyn AskOcr>,
    blobs: Arc<dyn AskBlob>,
    blob: u64,
) -> OcrOutcome {
    let result = ocr
        .recognize(
            Caller::default(),
            Look {
                source: Source::Blob(blob),
                region: None,
            },
        )
        .await;
    let _ = blobs.release(Caller::default(), BlobId { id: blob }).await;
    match result {
        Ok(recognized) => {
            let text = screenshot_text_of(&recognized);
            if text.is_empty() {
                OcrOutcome::Empty
            } else {
                let chars = char_count(&text);
                OcrOutcome::Text { text, chars }
            }
        }
        Err(failure) if failure.code == ImageCode::Unsupported.as_str() => OcrOutcome::NoLanguage,
        Err(failure) => OcrOutcome::Failed(failure.message),
    }
}

pub(crate) async fn handle_screenshot_action(
    run: ActionRun,
    image: Arc<dyn AskImage>,
    screenshots: Arc<dyn ScreenshotActions>,
    ai: Arc<dyn Ai>,
    island: Arc<dyn AskIsland>,
    unreadable_wording: String,
) -> ActionOutcome {
    match encode_source_to_jpeg(&*image, Source::Path(run.picture.path)).await {
        Ok(blob) => {
            let _ = screenshots
                .ran(
                    Caller::default(),
                    Ran {
                        run: run.run,
                        problem: None,
                        message: String::new(),
                    },
                )
                .await;
            let _ = island
                .open(
                    Caller::default(),
                    IslandOpen {
                        page: PAGE.to_owned(),
                    },
                )
                .await;
            let status = ai
                .status(
                    Caller::default(),
                    Which {
                        pictures: true,
                        choice: None,
                    },
                )
                .await;
            ActionOutcome::Prepared { blob, status }
        }
        Err(failure) => {
            let problem = if failure.message.trim().is_empty() {
                unreadable_wording
            } else {
                failure.message
            };
            let _ = screenshots
                .ran(
                    Caller::default(),
                    Ran {
                        run: run.run,
                        problem: Some(problem),
                        message: String::new(),
                    },
                )
                .await;
            ActionOutcome::Failed
        }
    }
}

pub(crate) async fn lend_picture(blobs: &dyn AskBlob, blob: u64) -> Result<(), Failure> {
    blobs
        .lend(
            Caller::default(),
            Lend {
                id: blob,
                plugin: SERVICES_ID.to_owned(),
                seconds: LOAN_SECONDS,
            },
        )
        .await
}

pub(crate) async fn open_pick(pick: Arc<dyn AskScreenPick>) -> Result<u64, Failure> {
    pick.open(Caller::default(), QuickPickOpen { quick: true })
        .await
        .map(|opened| opened.session)
}

pub(crate) async fn close_pick(pick: Arc<dyn AskScreenPick>, session: u64) -> Result<(), Failure> {
    pick.finish(
        Caller::default(),
        Finish {
            session,
            then: Then::Close,
        },
    )
    .await
}

pub(crate) async fn release_shot(blobs: Arc<dyn AskBlob>, shot: PickedShot) -> Result<(), Failure> {
    blobs
        .release(Caller::default(), BlobId { id: shot.blob })
        .await
        .map(drop)
}

use std::collections::VecDeque;

use fuyu_contracts_ai::{codes, translator};
use fuyu_plugin::api::{Caller, service};
use fuyu_plugin::{Cx, Env, Failure};
use fuyu_system_base::blob::{BlobV1, Id};
use fuyu_system_capture::pick::{Patch, Patching, ScreenPickV1, Shot};
use fuyu_system_capture::screen::Rect;
use fuyu_system_image::Source;
use fuyu_system_image::ocr::{Look, OcrV1, Paragraph, Recognized};

use crate::{Act, Screenshot};

service! {
    pub trait Translator as TranslatorV1 = "translator/v1" {
        async fn translate(translator::Translate) -> translator::Translated, within 120;
    }
}

const PAD_SHARE: i32 = 15;
const MIN_PAD: i32 = 2;
const HOPELESS: [&str; 4] = [codes::NO_KEY, codes::NO_ADDRESS, codes::NO_MODEL, codes::KEY_REJECTED];

pub type Piece = (usize, usize);

pub struct Block {
    area: Rect,
    size: u32,
    parts: Vec<String>,
    done: Vec<Option<String>>,
}

pub struct Translation {
    stamp: u64,
    session: u64,
    area: Rect,
    blocks: Vec<Block>,
    queue: VecDeque<Vec<Piece>>,
    trouble: Option<Failure>,
    busy: bool,
}

fn wide(letter: char) -> bool {
    matches!(u32::from(letter), 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF)
}

fn split(text: &str, most: usize) -> Vec<String> {
    let letters: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut start = 0;
    while letters.len() - start > most {
        let limit = start + most;
        let breaks = |letter: char| letter.is_whitespace() || "，。！？；,.!?;".contains(letter);
        let end = (start + most / 2..limit).rev().find(|at| breaks(letters[*at])).map_or(limit, |at| at + 1);
        parts.push(letters[start..end].iter().collect::<String>());
        start = end;
    }
    parts.push(letters[start..].iter().collect());
    parts.iter().map(|part| part.trim().to_owned()).filter(|part| !part.is_empty()).collect()
}

fn block(paragraph: &Paragraph) -> Option<Block> {
    let lines = i32::try_from(paragraph.lines.len()).ok().filter(|lines| *lines > 0)?;
    let tall = |height: u32| i32::try_from(height).unwrap_or(0);
    let size = (paragraph.lines.iter().map(|line| tall(line.bounds.height)).sum::<i32>() / lines).max(1);
    let pad = ((size * PAD_SHARE + 50) / 100).max(MIN_PAD);
    let bounds = paragraph.bounds;
    let area = Rect { x: bounds.x - pad, y: bounds.y - pad, width: tall(bounds.width) + pad * 2, height: tall(bounds.height) + pad * 2 };
    let parts = split(&paragraph.text, translator::MAX_CHARS);
    let done = vec![None; parts.len()];
    (!parts.is_empty()).then(|| Block { area, size: size.unsigned_abs(), parts, done })
}

fn batches(blocks: &[Block]) -> VecDeque<Vec<Piece>> {
    let mut batches: VecDeque<Vec<Piece>> = VecDeque::new();
    let mut length = 0;
    for (at, block) in blocks.iter().enumerate() {
        for (part, text) in block.parts.iter().enumerate().filter(|(part, _)| block.done[*part].is_none()) {
            let size = text.chars().count() + 1;
            match batches.back_mut().filter(|_| length + size <= translator::MAX_CHARS) {
                Some(batch) => {
                    batch.push((at, part));
                    length += size;
                }
                None => {
                    batches.push_back(vec![(at, part)]);
                    length = size;
                }
            }
        }
    }
    batches
}

fn joined(parts: &[Option<String>]) -> Option<String> {
    let mut whole = String::new();
    for part in parts {
        let part = part.as_deref()?;
        if whole.chars().last().is_some_and(|last| !wide(last)) {
            whole.push(' ');
        }
        whole.push_str(part);
    }
    Some(whole)
}

impl Translation {
    fn patches(&self) -> Vec<Patch> {
        self.blocks.iter().filter_map(|block| Some(Patch { area: block.area, text: joined(&block.done)?, size: block.size })).collect()
    }

    fn missing(&self) -> usize {
        self.blocks.iter().filter(|block| block.done.iter().any(Option::is_none)).count()
    }

    fn reason(&self, env: &Env) -> String {
        match &self.trouble {
            Some(failure) if failure.code.starts_with("translation.") => failure.message.clone(),
            _ => env.t("cover.cannotTranslate").to_owned(),
        }
    }
}

impl Screenshot {
    pub(crate) fn translate(&mut self, session: u64, shot: Shot, cx: &mut Cx<Act>) {
        if let Some(job) = self.translation.as_mut().filter(|job| job.session == session && job.area == shot.area) {
            let (busy, missing) = (job.busy, job.missing());
            self.release(shot.blob, cx);
            if busy {
                let notice = cx.t("cover.translating").to_owned();
                self.go_on(session, notice, cx);
            } else if missing > 0 {
                if let Some(job) = self.translation.as_mut() {
                    job.queue = batches(&job.blocks);
                    job.trouble = None;
                    job.busy = true;
                }
                let notice = cx.t("cover.translating").to_owned();
                self.go_on(session, notice, cx);
                self.pump(cx);
            } else {
                self.lay(String::new(), cx);
            }
            return;
        }
        self.stamp += 1;
        let stamp = self.stamp;
        self.translation = Some(Translation { stamp, session, area: shot.area, blocks: Vec::new(), queue: VecDeque::new(), trouble: None, busy: true });
        let notice = cx.t("cover.translating").to_owned();
        self.go_on(session, notice, cx);
        let (ocr, blobs) = (cx.service::<OcrV1>(), cx.service::<BlobV1>());
        let blob = shot.blob;
        cx.run(
            async move {
                let text = ocr.recognize(Caller::default(), Look { source: Source::Blob(blob), region: None }).await;
                if let Err(failure) = blobs.release(Caller::default(), Id { id: blob }).await {
                    eprintln!("a screenshot was not released: {failure}");
                }
                text
            },
            move |text| Act::Words(stamp, text),
        );
    }

    fn job(&mut self, stamp: u64) -> Option<&mut Translation> {
        self.translation.as_mut().filter(|job| job.stamp == stamp)
    }

    pub(crate) fn words(&mut self, stamp: u64, text: Result<Recognized, Failure>, cx: &mut Cx<Act>) {
        let Some(job) = self.job(stamp) else { return };
        let session = job.session;
        let trouble = match text {
            Ok(text) => {
                job.blocks = text.paragraphs.iter().filter_map(block).collect();
                job.queue = batches(&job.blocks);
                if !job.blocks.is_empty() {
                    return self.pump(cx);
                }
                "notice.noText"
            }
            Err(failure) => {
                eprintln!("the picture could not be read for translating: {failure}");
                if failure.code == Failure::UNSUPPORTED { "notice.noLanguage" } else { "notice.notRead" }
            }
        };
        self.translation = None;
        let notice = cx.t(trouble).to_owned();
        self.go_on(session, notice, cx);
    }

    fn pump(&mut self, cx: &mut Cx<Act>) {
        let Some(job) = self.translation.as_mut() else { return };
        let stamp = job.stamp;
        let Some(batch) = job.queue.pop_front() else { return self.translated_all(cx) };
        let text = batch.iter().map(|&(block, part)| job.blocks[block].parts[part].replace(['\r', '\n'], " ")).collect::<Vec<_>>().join("\n");
        let translator = cx.service::<TranslatorV1>();
        let request = translator::Translate { text, ..translator::Translate::default() };
        cx.run(async move { translator.translate(Caller::default(), request).await }, move |answer| Act::Translated(stamp, batch, answer.map(|answer| answer.text)));
    }

    pub(crate) fn translated(&mut self, stamp: u64, batch: Vec<Piece>, answer: Result<String, Failure>, cx: &mut Cx<Act>) {
        let Some(job) = self.job(stamp) else { return };
        match answer {
            Ok(text) => {
                let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
                if let [(block, part)] = batch[..] {
                    job.blocks[block].done[part] = (!lines.is_empty()).then(|| lines.join(" "));
                } else if lines.len() == batch.len() {
                    for (&(block, part), line) in batch.iter().zip(lines) {
                        job.blocks[block].done[part] = Some(line.to_owned());
                    }
                } else {
                    for &piece in batch.iter().rev() {
                        job.queue.push_front(vec![piece]);
                    }
                }
            }
            Err(failure) => {
                eprintln!("a part of the picture was not translated: {}", failure.code);
                if HOPELESS.iter().any(|code| failure.is(code)) {
                    job.queue.clear();
                }
                job.trouble = Some(failure);
            }
        }
        self.pump(cx);
    }

    fn translated_all(&mut self, cx: &mut Cx<Act>) {
        let Some(job) = self.translation.as_mut() else { return };
        job.busy = false;
        let (session, missing, nothing) = (job.session, job.missing(), job.patches().is_empty());
        if nothing {
            let notice = job.reason(cx);
            self.translation = None;
            return self.go_on(session, notice, cx);
        }
        let notice = if missing > 0 {
            let reason = job.reason(cx);
            cx.tf("cover.partly", &[("count", &missing), ("reason", &reason)])
        } else {
            String::new()
        };
        self.lay(notice, cx);
    }

    fn lay(&self, notice: String, cx: &mut Cx<Act>) {
        let Some(job) = &self.translation else { return };
        let patching = Patching { session: job.session, patches: job.patches(), notice };
        let pick = cx.service::<ScreenPickV1>();
        cx.send(async move { pick.patch(Caller::default(), patching).await });
    }

    pub(crate) fn forget_translation(&mut self, session: u64) {
        self.translation.take_if(|job| job.session == session);
    }
}

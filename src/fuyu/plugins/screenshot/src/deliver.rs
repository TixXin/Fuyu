use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::blob::{Blob, BlobV1, Id, Save};
use fuyu_system_capture::pick::{Redact, ScreenPickV1, Shot};
use fuyu_system_capture::screen::Rect;
use fuyu_system_data::fs::{At, Fs, FsV1};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Image, ImageV1, Probe};
use fuyu_system_image::ocr::{Codes, Look, Ocr, OcrV1, Recognized};
use fuyu_system_input::clipboard::{Clipboard, ClipboardV1, Content, Data, Write};

use crate::history::{Entry, FOLDER, Reservation, full_path, numbered_name_except};
use crate::{Act, Screenshot, redact, save};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Copy,
    Save { copy: bool },
    Stitched,
    Text,
}

#[derive(Debug)]
pub enum Success {
    Copied { file: Option<String> },
    Saved { path: String, file: Option<String>, copied: Option<bool> },
    Text { line: Option<String>, latin_missing: bool },
    NotSaved { failure: Failure, copied: bool },
}

#[derive(Debug)]
pub struct Delivered {
    pub session: u64,
    pub job: Job,
    pub entry: Option<Entry>,
    pub width: u32,
    pub height: u32,
    pub origin: save::Origin,
    pub result: Result<Success, Failure>,
    pub _guard: Option<Reservation>,
}

struct Services {
    fs: Arc<dyn Fs>,
    blobs: Arc<dyn Blob>,
    clipboard: Arc<dyn Clipboard>,
    image: Arc<dyn Image>,
    ocr: Arc<dyn Ocr>,
}

struct Plan {
    session: u64,
    job: Job,
    blob: u64,
    area: Rect,
    entry: Option<Entry>,
    wanted: save::Wanted,
    data_dir: String,
    guard: Option<Reservation>,
}

fn picture(path: Data, file: Option<String>) -> Write {
    let content = Content { image: Some(path), files: file.into_iter().collect(), ..Content::default() };
    Write { content, unrecorded: false }
}

async fn keep(services: &Services, blob: u64, entry: &Entry, data_dir: &str) -> Option<String> {
    let folder = At { path: FOLDER.to_owned() };
    let rel = entry.file();
    let saved = match services.fs.create_dir(Caller::default(), folder).await {
        Ok(()) => services.blobs.save(Caller::default(), Save { id: blob, path: rel.clone() }).await,
        Err(failure) => Err(failure),
    };
    saved
        .inspect_err(|failure| eprintln!("the screenshot was not kept in the history: {failure}"))
        .ok()
        .map(|saved| full_path(data_dir, &saved.path))
}

pub(crate) async fn measured(image: &dyn Image, mut entry: Entry, path: String) -> Entry {
    match image.info(Caller::default(), Probe { source: Source::Path(path) }).await {
        Ok(info) => (entry.width, entry.height) = (info.width, info.height),
        Err(failure) => eprintln!("the size of a screenshot could not be told: {failure}"),
    }
    entry
}

async fn read_text(services: &Services, blob: u64) -> Result<Success, Failure> {
    let look = Look { source: Source::Blob(blob), region: None };
    let text = services.ocr.recognize(Caller::default(), look).await?;
    let line = text.text.lines().find(|line| !line.trim().is_empty()).map(|line| line.trim().to_owned());
    if line.is_some() {
        let write = Write { content: Content::text(text.text), unrecorded: false };
        services.clipboard.write(Caller::default(), write).await.map_err(|failure| Failure::new("text-not-copied", failure.message))?;
    }
    Ok(Success::Text { line, latin_missing: text.latin_missing })
}

async fn run(services: Services, mut plan: Plan) -> Delivered {
    let entry = plan.entry.take();
    let blob = plan.blob;
    let mut kept = None;
    let side = |length: i32| u32::try_from(length).unwrap_or(0);
    let (width, height) = (side(plan.area.width), side(plan.area.height));
    let result = match plan.job {
        Job::Text => read_text(&services, blob).await,
        Job::Save { copy } => match save::to_folder(&*services.fs, &*services.image, &*services.blobs, blob, &plan.wanted).await {
            Ok(path) => {
                if let Some(wanted) = &entry {
                    kept = keep(&services, blob, wanted, &plan.data_dir).await;
                }
                let copied = if copy {
                    let write = picture(Data::Blob(blob), kept.clone());
                    let written = services.clipboard.write(Caller::default(), write).await;
                    Some(written.inspect_err(|failure| eprintln!("the saved screenshot was not copied: {failure}")).is_ok())
                } else {
                    None
                };
                Ok(Success::Saved { path, file: kept.clone(), copied })
            }
            Err(failure) => Err(failure),
        },
        Job::Stitched => match save::to_folder(&*services.fs, &*services.image, &*services.blobs, blob, &plan.wanted).await {
            Ok(path) => {
                if let Some(wanted) = &entry {
                    kept = keep(&services, blob, wanted, &plan.data_dir).await;
                }
                Ok(Success::Saved { path, file: kept.clone(), copied: None })
            }
            Err(failure) => {
                if let Some(wanted) = &entry {
                    kept = keep(&services, blob, wanted, &plan.data_dir).await;
                }
                let copied = kept.is_none() && services.clipboard.write(Caller::default(), picture(Data::Blob(blob), None)).await.is_ok();
                Ok(Success::NotSaved { failure, copied })
            }
        },
        Job::Copy => {
            if let Some(wanted) = &entry {
                kept = keep(&services, blob, wanted, &plan.data_dir).await;
            }
            let write = picture(Data::Blob(blob), kept.clone());
            services.clipboard.write(Caller::default(), write).await.map(|()| Success::Copied { file: kept.clone() })
        }
    };
    if let Err(failure) = services.blobs.release(Caller::default(), Id { id: blob }).await {
        eprintln!("a screenshot was not released: {failure}");
    }
    let entry = match entry.zip(kept) {
        Some((entry, path)) => Some(measured(&*services.image, entry, path).await),
        None => None,
    };
    let (width, height) = entry.as_ref().map_or((width, height), |entry| (entry.width, entry.height));
    Delivered { session: plan.session, job: plan.job, entry, width, height, origin: plan.wanted.origin, result, _guard: plan.guard }
}

impl Screenshot {
    pub(crate) fn new_entry(&self, area: Rect, wanted: &save::Wanted, cx: &Cx<Act>) -> (Option<Entry>, Option<Reservation>) {
        let days: u32 = self.setting(cx, "historyDays");
        if days == 0 {
            return (None, None);
        }
        let stem = save::stem(&wanted.template, wanted.local_ms, &wanted.origin);
        let (name, guard) = self.reserved_history.reserve_with(|taken| numbered_name_except(&self.history, taken, &stem));
        let side = |length: i32| u32::try_from(length).unwrap_or(0);
        let entry = Entry {
            name,
            at_ms: cx.now_ms(),
            width: side(area.width),
            height: side(area.height),
            text: None,
            kept: false,
            app: wanted.origin.app.clone(),
            title: wanted.origin.title.clone(),
        };
        (Some(entry), Some(guard))
    }

    pub(crate) fn deliver(&mut self, session: u64, job: Job, shot: Shot, origin: save::Origin, cx: &mut Cx<Act>) {
        let wanted = save::Wanted {
            folder: self.setting(cx, "saveFolder"),
            folder_name: cx.t("save.folderName").to_owned(),
            format: self.setting(cx, "saveFormat"),
            template: self.setting(cx, "fileName"),
            local_ms: cx.local_ms(),
            origin,
        };
        let services = Services {
            fs: cx.service::<FsV1>(),
            blobs: cx.service::<BlobV1>(),
            clipboard: cx.service::<ClipboardV1>(),
            image: cx.service::<ImageV1>(),
            ocr: cx.service::<OcrV1>(),
        };
        let (entry, guard) = if job == Job::Text { (None, None) } else { self.new_entry(shot.area, &wanted, cx) };
        let data_dir = cx.data_dir().to_owned();
        let plan = Plan { session, job, blob: shot.blob, area: shot.area, entry, wanted, data_dir, guard };
        cx.run(run(services, plan), |delivered| Act::Delivered(Box::new(delivered)));
    }

    pub(crate) fn release(&self, blob: u64, cx: &mut Cx<Act>) {
        let blobs = cx.service::<BlobV1>();
        cx.send(async move { blobs.release(Caller::default(), Id { id: blob }).await.map(drop) });
    }

    pub(crate) fn redact(&mut self, session: u64, shot: Shot, cx: &mut Cx<Act>) {
        let (ocr, blobs) = (cx.service::<OcrV1>(), cx.service::<BlobV1>());
        let blob = shot.blob;
        let work = async move {
            let look = Look { source: Source::Blob(blob), region: None };
            let text: Result<Recognized, Failure> = ocr.recognize(Caller::default(), look.clone()).await;
            let codes: Result<Codes, Failure> = ocr.read_qr(Caller::default(), look).await;
            if let Err(failure) = blobs.release(Caller::default(), Id { id: blob }).await {
                eprintln!("a screenshot was not released: {failure}");
            }
            match (text, codes) {
                (Err(failure), Err(_)) => Err(failure),
                (text, codes) => Ok(redact::areas(&text.unwrap_or_default(), &codes.unwrap_or_default())),
            }
        };
        cx.run(work, move |areas| Act::Redacted(session, areas));
    }

    pub(crate) fn redacted(&mut self, session: u64, areas: Result<Vec<Rect>, Failure>, cx: &mut Cx<Act>) {
        match areas {
            Ok(mut areas) if !areas.is_empty() => {
                areas.truncate(fuyu_system_capture::pick::MAX_REDACTIONS);
                let pick = cx.service::<ScreenPickV1>();
                cx.send(async move { pick.redact(Caller::default(), Redact { session, areas }).await });
            }
            Ok(_) => {
                let notice = cx.t("cover.nothingToHide").to_owned();
                self.go_on(session, notice, cx);
            }
            Err(failure) => {
                eprintln!("the picture could not be read for hiding: {failure}");
                let notice = cx.t("cover.cannotRead").to_owned();
                self.go_on(session, notice, cx);
            }
        }
    }
}

use std::sync::Arc;

use fuyu_contracts_capture::pins::{Pin, Pins, PinsV1};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::blob::{Blob, BlobV1, Id, Save};
use fuyu_system_capture::pick::{Redact, ScreenPickV1, Shot};
use fuyu_system_capture::screen::{Point, Rect};
use fuyu_system_data::fs::{At, Fs, FsV1, Remove};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Image, ImageV1, Probe};
use fuyu_system_image::ocr::{Codes, Look, Ocr, OcrV1, Recognized};
use fuyu_system_input::clipboard::{Clipboard, ClipboardV1, Content, Data, Write};

use crate::history::{Entry, FOLDER, numbered_name};
use crate::{Act, Screenshot, redact, save};

const PIN_FOLDER: &str = "tmp";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Copy,
    Save { copy: bool },
    Pin,
    Text,
}

#[derive(Debug)]
pub enum Success {
    Copied { file: Option<String> },
    Saved { path: String, file: Option<String>, copied: Option<bool> },
    Pinned,
    Text { line: Option<String>, latin_missing: bool },
}

#[derive(Debug)]
pub struct Delivered {
    pub session: u64,
    pub job: Job,
    pub entry: Option<Entry>,
    pub result: Result<Success, Failure>,
}

struct Services {
    fs: Arc<dyn Fs>,
    blobs: Arc<dyn Blob>,
    clipboard: Arc<dyn Clipboard>,
    image: Arc<dyn Image>,
    ocr: Arc<dyn Ocr>,
    pins: Arc<dyn Pins>,
}

struct Plan {
    session: u64,
    job: Job,
    blob: u64,
    area: Rect,
    entry: Option<Entry>,
    wanted: save::Wanted,
}

fn picture(path: Data, file: Option<String>) -> Write {
    let content = Content { image: Some(path), files: file.into_iter().collect(), ..Content::default() };
    Write { content, unrecorded: false }
}

async fn keep(services: &Services, blob: u64, entry: &Entry) -> Option<String> {
    let folder = At { path: FOLDER.to_owned() };
    let saved = match services.fs.create_dir(Caller::default(), folder).await {
        Ok(()) => services.blobs.save(Caller::default(), Save { id: blob, path: entry.file() }).await,
        Err(failure) => Err(failure),
    };
    saved.inspect_err(|failure| eprintln!("the screenshot was not kept in the history: {failure}")).ok().map(|saved| saved.path)
}

async fn measured(services: &Services, mut entry: Entry, path: String) -> Entry {
    match services.image.info(Caller::default(), Probe { source: Source::Path(path) }).await {
        Ok(info) => (entry.width, entry.height) = (info.width, info.height),
        Err(failure) => eprintln!("the size of a screenshot could not be told: {failure}"),
    }
    entry
}

async fn pin(services: &Services, plan: &Plan, file: Option<&str>) -> Result<(), Failure> {
    let at = Some(Point { x: plan.area.x, y: plan.area.y });
    if let Some(path) = file {
        return services.pins.pin(Caller::default(), Pin { path: path.to_owned(), at }).await.map(drop);
    }
    services.fs.create_dir(Caller::default(), At { path: PIN_FOLDER.to_owned() }).await?;
    let temporary = format!("{PIN_FOLDER}/pin-{}.png", plan.session);
    let saved = services.blobs.save(Caller::default(), Save { id: plan.blob, path: temporary.clone() }).await?;
    let pinned = services.pins.pin(Caller::default(), Pin { path: saved.path, at }).await.map(drop);
    let remove = Remove { path: temporary, recursive: false, permanent: true };
    if let Err(failure) = services.fs.remove(Caller::default(), remove).await {
        eprintln!("a temporary picture was not removed: {failure}");
    }
    pinned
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
    let result = match plan.job {
        Job::Text => read_text(&services, blob).await,
        Job::Save { copy } => match save::to_folder(&*services.fs, &*services.image, &*services.blobs, blob, &plan.wanted).await {
            Ok(path) => {
                if let Some(wanted) = &entry {
                    kept = keep(&services, blob, wanted).await;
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
        Job::Copy => {
            if let Some(wanted) = &entry {
                kept = keep(&services, blob, wanted).await;
            }
            let write = picture(Data::Blob(blob), kept.clone());
            services.clipboard.write(Caller::default(), write).await.map(|()| Success::Copied { file: kept.clone() })
        }
        Job::Pin => {
            if let Some(wanted) = &entry {
                kept = keep(&services, blob, wanted).await;
            }
            pin(&services, &plan, kept.as_deref()).await.map(|()| Success::Pinned)
        }
    };
    if let Err(failure) = services.blobs.release(Caller::default(), Id { id: blob }).await {
        eprintln!("a screenshot was not released: {failure}");
    }
    let entry = match entry.zip(kept) {
        Some((entry, path)) => Some(measured(&services, entry, path).await),
        None => None,
    };
    Delivered { session: plan.session, job: plan.job, entry, result }
}

impl Screenshot {
    fn new_entry(&self, area: Rect, wanted: &save::Wanted, cx: &Cx<Act>) -> Option<Entry> {
        let days: u32 = self.setting(cx, "historyDays");
        (days > 0).then(|| {
            let stem = save::stem(&wanted.template, wanted.local_ms, &wanted.origin);
            let name = numbered_name(&self.history, &stem);
            let side = |length: i32| u32::try_from(length).unwrap_or(0);
            Entry { name, at_ms: cx.now_ms(), width: side(area.width), height: side(area.height), text: None, kept: false }
        })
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
            pins: cx.service::<PinsV1>(),
        };
        let entry = if job == Job::Text { None } else { self.new_entry(shot.area, &wanted, cx) };
        let plan = Plan { session, job, blob: shot.blob, area: shot.area, entry, wanted };
        cx.run(run(services, plan), Act::Delivered);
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

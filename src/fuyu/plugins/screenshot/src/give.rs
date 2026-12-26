use std::collections::BTreeMap;
use std::future::poll_fn;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Poll;

use fuyu_contracts_capture::screenshots::{Screenshots, ScreenshotsV1, Take, Taken, Then};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Cx, Failure, Handle};
use fuyu_system_base::blob::{BlobV1, Id};
use fuyu_system_capture::screen::Rect;
use fuyu_system_data::fs::{At, FsV1, Remove};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format, ImageV1, Output, Run};
use fuyu_system_input::clipboard::{ClipboardV1, Content, Data, Write};

use crate::history::{Entry, FOLDER, Reservation, full_path};
use crate::save::{self, Origin};
use crate::{Act, Screenshot};

#[derive(Default)]
struct Tickets {
    next: u64,
    waiting: BTreeMap<u64, Option<Result<Taken, Failure>>>,
}

#[derive(Clone, Default)]
pub struct SharedTickets(Arc<Mutex<Tickets>>);

impl SharedTickets {
    fn open(&self) -> u64 {
        let mut locked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        locked.next += 1;
        let id = locked.next;
        locked.waiting.insert(id, None);
        id
    }

    fn poll(&self, id: u64) -> Option<Result<Taken, Failure>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).waiting.get_mut(&id).and_then(Option::take)
    }

    fn finish(&self, id: u64, answer: Result<Taken, Failure>) {
        if let Some(slot) = self.0.lock().unwrap_or_else(PoisonError::into_inner).waiting.get_mut(&id) {
            *slot = Some(answer);
        }
    }

    fn drop_ticket(&self, id: u64) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).waiting.remove(&id);
    }
}

struct Guarded<'a> {
    tickets: &'a SharedTickets,
    id: u64,
}

impl Drop for Guarded<'_> {
    fn drop(&mut self) {
        self.tickets.drop_ticket(self.id);
    }
}

pub struct GiveServer {
    pub tickets: SharedTickets,
    pub handle: Handle<Act>,
}

impl Screenshots for GiveServer {
    fn take(&self, _caller: Caller, request: Take) -> BoxFuture<'_, Result<Taken, Failure>> {
        Box::pin(async move {
            if request.path.trim().is_empty() {
                return Err(Failure::new(Failure::BAD_PARAMS, "the picture path is empty"));
            }
            let id = self.tickets.open();
            let _guarded = Guarded { tickets: &self.tickets, id };
            self.handle.post(Act::BeginTake(id, request));
            poll_fn(|_| match self.tickets.poll(id) {
                Some(result) => Poll::Ready(result),
                None => Poll::Pending,
            })
            .await
        })
    }
}

pub enum TakeFinished {
    Copied {
        entry: Option<Entry>,
        file: Option<String>,
        width: u32,
        height: u32,
        _guard: Option<Reservation>,
    },
    Saved {
        path: String,
        entry: Option<Entry>,
        file: Option<String>,
        width: u32,
        height: u32,
        _guard: Option<Reservation>,
    },
}

fn parent(path: &str) -> String {
    path.rsplit_once('/').map_or(path, |(folder, _)| folder).to_owned()
}

impl Screenshot {
    pub(crate) fn start_give(&self, cx: &mut Cx<Act>) {
        let server = GiveServer { tickets: self.tickets.clone(), handle: cx.handle() };
        cx.provide::<ScreenshotsV1>(Arc::new(server));
    }

    pub(crate) fn begin_take(&mut self, ticket: u64, request: Take, cx: &mut Cx<Act>) {
        let source_path = request.path.trim().to_owned();
        let wanted = save::Wanted {
            folder: self.setting(cx, "saveFolder"),
            folder_name: cx.t("save.folderName").to_owned(),
            format: self.setting(cx, "saveFormat"),
            template: self.setting(cx, "fileName"),
            local_ms: cx.local_ms(),
            origin: Origin::default(),
        };
        let (entry, guard) = self.new_entry(Rect::new(0, 0, 0, 0), &wanted, cx);
        let data_dir = cx.data_dir().to_owned();
        let reserved_saves = self.reserved_saves.clone();
        let (fs, image, blobs, clipboard) = (
            cx.service::<FsV1>(),
            cx.service::<ImageV1>(),
            cx.service::<BlobV1>(),
            cx.service::<ClipboardV1>(),
        );
        cx.run(
            async move {
                if request.then == Then::Save {
                    save::folder(&*fs, &wanted).await?;
                }
                if let Some(mut entry) = entry {
                    let rel = entry.file();
                    let full = full_path(&data_dir, &rel);
                    fs.create_dir(Caller::default(), At::new(FOLDER.to_owned())).await?;
                    let copy_run = Run::new(Source::Path(source_path))
                        .with_steps(Vec::new())
                        .with_format(Some(Format::Png))
                        .with_quality(None)
                        .with_output(Output::File(rel.clone()));
                    let made = image.run(Caller::default(), copy_run).await?;
                    entry.width = made.width;
                    entry.height = made.height;
                    return match request.then {
                        Then::Copy => {
                            let content = Content::new().with_image(Some(Data::Path(full.clone()))).with_files(vec![full.clone()]);
                            if let Err(failure) = clipboard.write(Caller::default(), Write::new(content).with_unrecorded(false)).await {
                                let _ = fs.remove(Caller::default(), Remove::new(rel).with_recursive(false).with_permanent(true)).await;
                                return Err(failure);
                            }
                            Ok(TakeFinished::Copied { entry: Some(entry), file: Some(full), width: made.width, height: made.height, _guard: guard })
                        }
                        Then::Save => match save::source_to_folder(&*fs, &*image, Source::Path(rel.clone()), &reserved_saves, &wanted).await {
                            Ok((path, _)) => {
                                Ok(TakeFinished::Saved { path, entry: Some(entry), file: Some(full), width: made.width, height: made.height, _guard: guard })
                            }
                            Err(failure) => {
                                let _ = fs.remove(Caller::default(), Remove::new(rel).with_recursive(false).with_permanent(true)).await;
                                Err(failure)
                            }
                        },
                        _ => Err(Failure::new(Failure::UNSUPPORTED, "unknown screenshot action")),
                    };
                }
                match request.then {
                    Then::Copy => {
                        let run = Run::new(Source::Path(source_path))
                            .with_steps(Vec::new())
                            .with_format(Some(Format::Png))
                            .with_quality(None)
                            .with_output(Output::Blob);
                        let made = image.run(Caller::default(), run).await?;
                        let blob = made.blob.ok_or_else(|| Failure::new("failed", "no picture blob"))?;
                        let content = Content::new().with_image(Some(Data::Blob(blob))).with_files(Vec::new());
                        let copied = clipboard.write(Caller::default(), Write::new(content).with_unrecorded(false)).await;
                        let _ = blobs.release(Caller::default(), Id::new(blob)).await;
                        copied?;
                        Ok(TakeFinished::Copied { entry: None, file: None, width: made.width, height: made.height, _guard: None })
                    }
                    Then::Save => {
                        let (path, made) = save::source_to_folder(&*fs, &*image, Source::Path(source_path), &reserved_saves, &wanted).await?;
                        let full = full_path(&data_dir, &path);
                        Ok(TakeFinished::Saved { path, entry: None, file: Some(full), width: made.width, height: made.height, _guard: None })
                    }
                    _ => Err(Failure::new(Failure::UNSUPPORTED, "unknown screenshot action")),
                }
            },
            move |done| Act::EndTake(ticket, Box::new(done)),
        );
    }

    pub(crate) fn end_take(&mut self, ticket: u64, done: Result<TakeFinished, Failure>, cx: &mut Cx<Act>) {
        let answer = match done {
            Ok(TakeFinished::Copied { entry, file, width, height, _guard }) => {
                let history_name = entry.as_ref().map(|item| item.name.clone());
                if let Some(entry) = entry {
                    self.history.retain(|known| known.name != entry.name);
                    self.history.insert(0, entry);
                    self.prune(cx);
                    self.read_next(cx);
                }
                if let Some(file) = file {
                    self.card("card.copied", String::new(), Some(file), history_name, None, width, height, Origin::default(), cx);
                }
                Ok(Taken::new().with_path(None))
            }
            Ok(TakeFinished::Saved { path, entry, file, width, height, _guard }) => {
                let history_name = entry.as_ref().map(|item| item.name.clone());
                if let Some(entry) = entry {
                    self.history.retain(|known| known.name != entry.name);
                    self.history.insert(0, entry);
                    self.prune(cx);
                    self.read_next(cx);
                }
                let folder = parent(&path);
                self.card("card.saved", path.clone(), file, history_name, Some(folder), width, height, Origin::default(), cx);
                Ok(Taken::new().with_path(Some(path)))
            }
            Err(failure) => Err(failure),
        };
        self.tickets.finish(ticket, answer);
    }
}

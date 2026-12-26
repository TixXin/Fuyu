use std::sync::Arc;

use fuyu_contracts_capture::screenshots::{BAD_FOLDER, ScreenshotsV1, Take, Then};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_capture::pin_window::{Annotate, PinWindowV1, PinWindows, Say, Update};
use fuyu_system_data::fs::FsV1;
use fuyu_system_image::Source;
use fuyu_system_image::image::ImageV1;
use fuyu_system_image::ocr::{Look, OcrV1};
use fuyu_system_input::clipboard::{ClipboardV1, Content, Data, Write};

use crate::menu::Command;
use crate::picture::{Change, Style};
use crate::{Act, Made, Pins, full, intake, save, window_id};

async fn tell(windows: Arc<dyn PinWindows>, id: String, text: String) -> Result<(), Failure> {
    windows.say(Caller::default(), Say { id, text }).await
}

impl Pins {
    pub(super) fn say(&self, n: u64, key: &str, cx: &mut Cx<Act>) {
        let (windows, text) = (cx.service::<PinWindowV1>(), cx.tf(key, &[]));
        cx.send(tell(windows, window_id(n), text));
    }

    pub(super) fn choose(&mut self, n: u64, command: Command, cx: &mut Cx<Act>) {
        let Some(at) = self.index(n) else { return };
        if self.pins[at].folded && command.needs_open() {
            return;
        }
        match command {
            Command::Copy => self.copy(n, at, cx),
            Command::Save => self.save(n, at, cx),
            Command::Text => self.read(n, at, cx),
            Command::Annotate => self.annotate(n, at, cx),
            Command::Left => self.change(at, &Change::Left, cx),
            Command::Right => self.change(at, &Change::Right, cx),
            Command::FlipX => self.change(at, &Change::FlipX, cx),
            Command::FlipY => self.change(at, &Change::FlipY, cx),
            Command::Beautify => {
                let style = Style::read(cx);
                self.change(at, &Change::Beautify(style), cx);
            }
            Command::Actual => self.update(Update { id: window_id(n), zoom: Some(1.0), ..Update::default() }, cx),
            Command::Fold => {
                let folded = Some(!self.pins[at].folded);
                self.update(Update { id: window_id(n), folded, ..Update::default() }, cx);
            }
            Command::Through => self.update(Update { id: window_id(n), click_through: Some(true), ..Update::default() }, cx),
            Command::Hide => self.toggle(cx),
            Command::Close => self.close(n, cx),
            Command::CloseAll => self.close_all(cx),
        }
    }

    fn update(&mut self, update: Update, cx: &mut Cx<Act>) {
        let windows = cx.service::<PinWindowV1>();
        cx.run(async move { windows.update(Caller::default(), update).await }, Act::Updated);
    }

    fn picture(&self, at: usize) -> String {
        intake::file_name(self.pins[at].n, self.pins[at].rev)
    }

    fn copy(&mut self, n: u64, at: usize, cx: &mut Cx<Act>) {
        let path = full(cx.data_dir(), &self.picture(at));
        let (clipboard, windows) = (cx.service::<ClipboardV1>(), cx.service::<PinWindowV1>());
        let (copied, failed) = (cx.tf("say.copied", &[]), cx.tf("say.copyFailed", &[]));
        cx.send(async move {
            let content = Content { image: Some(Data::Path(path)), ..Content::default() };
            let written = clipboard.write(Caller::default(), Write { content, unrecorded: false }).await;
            tell(windows, window_id(n), if written.is_ok() { copied } else { failed }).await?;
            written
        });
    }

    fn save(&mut self, n: u64, at: usize, cx: &mut Cx<Act>) {
        let source = self.picture(at);
        let take = Take { path: full(cx.data_dir(), &source), then: Then::Save };
        let own = save::Own { source, folder_name: cx.tf("save.folder", &[]), local_ms: cx.local_ms() };
        let screenshots = cx.service::<ScreenshotsV1>();
        let (fs, image, windows) = (cx.service::<FsV1>(), cx.service::<ImageV1>(), cx.service::<PinWindowV1>());
        let (saved, saved_to) = (cx.tf("say.savedShort", &[]), cx.tf("say.saved", &[]));
        let (failed, bad_folder) = (cx.tf("say.saveFailed", &[]), cx.tf("say.badFolder", &[]));
        cx.send(async move {
            let result = match screenshots.take(Caller::default(), take).await {
                Ok(taken) => Ok(taken.path),
                Err(failure) if failure.is(Failure::NOT_READY) => save::save(&*fs, &*image, own).await.map(Some),
                Err(failure) => Err(failure),
            };
            let text = match &result {
                Ok(Some(path)) => saved_to.replace("{path}", path),
                Ok(None) => saved,
                Err(failure) if failure.is(BAD_FOLDER) => bad_folder,
                Err(_) => failed,
            };
            tell(windows, window_id(n), text).await?;
            result.map(drop)
        });
    }

    fn read(&mut self, n: u64, at: usize, cx: &mut Cx<Act>) {
        let look = Look { source: Source::Path(self.picture(at)), region: None };
        let (ocr, clipboard, windows) = (cx.service::<OcrV1>(), cx.service::<ClipboardV1>(), cx.service::<PinWindowV1>());
        let text = |key: &str| cx.tf(key, &[]);
        let (reading, copied, none) = (text("say.reading"), text("say.textCopied"), text("say.noText"));
        let (no_reader, unread, uncopied) = (text("say.noReader"), text("say.readFailed"), text("say.copyFailed"));
        cx.send(async move {
            let id = window_id(n);
            tell(Arc::clone(&windows), id.clone(), reading).await?;
            let said = match ocr.recognize(Caller::default(), look).await {
                Ok(found) if found.text.trim().is_empty() => none,
                Ok(found) => {
                    let write = Write { content: Content::text(found.text), unrecorded: false };
                    match clipboard.write(Caller::default(), write).await {
                        Ok(()) => copied,
                        Err(_) => uncopied,
                    }
                }
                Err(failure) if failure.code == Failure::UNSUPPORTED => no_reader,
                Err(_) => unread,
            };
            tell(windows, id, said).await
        });
    }

    fn annotate(&mut self, n: u64, at: usize, cx: &mut Cx<Act>) {
        if self.pins[at].changing {
            return;
        }
        let annotate = Annotate { id: window_id(n), to: intake::file_name(n, self.pins[at].rev + 1) };
        let windows = cx.service::<PinWindowV1>();
        cx.send(async move { windows.annotate(Caller::default(), annotate).await });
    }

    fn change(&mut self, at: usize, change: &Change, cx: &mut Cx<Act>) {
        let pin = &mut self.pins[at];
        if pin.changing {
            return;
        }
        pin.changing = true;
        let (n, rev) = (pin.n, pin.rev + 1);
        let source = Source::Path(intake::file_name(n, pin.rev));
        let steps = change.steps(pin.scale);
        let image = cx.service::<ImageV1>();
        cx.run(
            async move { intake::make(&*image, source, steps, intake::file_name(n, rev)).await },
            move |done| Act::Made(Made { n, rev, done }),
        );
    }
}

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_data::fs::{FsV1, Remove, Stat, State};
use fuyu_system_image::Source;
use fuyu_system_image::ocr::{Look, OcrV1, Recognized};
use fuyu_system_input::clipboard::{ClipboardV1, Content, Data, Write};
use fuyu_system_integration::shell::{Open, ShellIntegrationV1};

use crate::history::{Entry, FOLDER, MAX_TEXT, expired, full_path, make_room};
use crate::save::Origin;
use crate::{Act, Screenshot};

impl Screenshot {
    fn entry(&self, name: &str) -> Option<&Entry> {
        self.history.iter().find(|entry| entry.name == name)
    }

    fn remove_file(path: String, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        cx.send(async move { fs.remove(Caller::default(), Remove::new(path).with_recursive(false).with_permanent(true)).await });
    }

    pub(crate) fn prune(&mut self, cx: &mut Cx<Act>) {
        let days: u32 = self.setting(cx, "historyDays");
        for gone in expired(&mut self.history, days, cx.now_ms()) {
            Self::remove_file(gone.file(), cx);
        }
        make_room(&mut self.history);
    }

    pub(crate) fn copy_entry(&mut self, name: String, cx: &mut Cx<Act>) {
        let Some(file) = self.entry(&name).map(Entry::file) else { return };
        let full = full_path(cx.data_dir(), &file);
        let (fs, clipboard) = (cx.service::<FsV1>(), cx.service::<ClipboardV1>());
        let work = async move {
            let states = fs.stat(Caller::default(), Stat::new(vec![file])).await?;
            if states.first().is_some_and(|status| status.state == State::Missing) {
                return Ok(false);
            }
            let content = Content::new().with_image(Some(Data::Path(full.clone()))).with_files(vec![full]);
            clipboard.write(Caller::default(), Write::new(content).with_unrecorded(false)).await?;
            Ok(true)
        };
        cx.run(work, move |copied| Act::Copied(name, copied));
    }

    pub(crate) fn copied(&mut self, name: &str, copied: Result<bool, Failure>, cx: &mut Cx<Act>) {
        match copied {
            Ok(true) => {
                if let Some(entry) = self.entry(name).cloned() {
                    let full = full_path(cx.data_dir(), &entry.file());
                    let origin = Origin { app: entry.app, title: entry.title };
                    self.card("card.copied", String::new(), Some(full), Some(entry.name), None, entry.width, entry.height, origin, cx);
                } else {
                    self.card("card.copied", String::new(), None, None, None, 0, 0, Origin::default(), cx);
                }
            }
            Ok(false) => {
                self.history.retain(|entry| entry.name != name);
                self.notice("notice.gone", cx);
            }
            Err(failure) => self.failed("notice.notCopied", &failure, cx),
        }
    }

    pub(crate) fn delete(&self, name: String, cx: &mut Cx<Act>) {
        let Some(path) = self.entry(&name).map(Entry::file) else { return };
        let fs = cx.service::<FsV1>();
        let remove = Remove::new(path).with_recursive(false).with_permanent(true);
        cx.run(async move { fs.remove(Caller::default(), remove).await }, move |removed| Act::Removed(name, removed));
    }

    pub(crate) fn removed(&mut self, name: &str, removed: Result<(), Failure>, cx: &mut Cx<Act>) {
        match removed {
            Err(failure) if failure.code != Failure::NOT_FOUND => self.failed("notice.notDeleted", &failure, cx),
            _ => self.history.retain(|entry| entry.name != name),
        }
    }

    pub(crate) fn forget(&self, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        let remove = Remove::new(FOLDER.to_owned()).with_recursive(true).with_permanent(true);
        cx.run(async move { fs.remove(Caller::default(), remove).await }, Act::Forgot);
    }

    pub(crate) fn forgot(&mut self, removed: Result<(), Failure>, cx: &mut Cx<Act>) {
        match removed {
            Err(failure) if failure.code != Failure::NOT_FOUND => self.failed("notice.notDeleted", &failure, cx),
            _ => self.history.clear(),
        }
    }

    pub(crate) fn open_folder(path: String, cx: &mut Cx<Act>) {
        let shell = cx.service::<ShellIntegrationV1>();
        cx.send(async move { shell.open(Caller::default(), Open::new(path)).await });
    }

    pub(crate) fn read_next(&mut self, cx: &mut Cx<Act>) {
        if self.reading || self.cannot_read || !self.old_queue.is_empty() || !self.setting::<bool>(cx, "historyText") {
            return;
        }
        let Some(entry) = self.history.iter().find(|entry| entry.text.is_none()) else { return };
        let (name, path) = (entry.name.clone(), full_path(cx.data_dir(), &entry.file()));
        self.reading = true;
        let ocr = cx.service::<OcrV1>();
        let look = Look::new(Source::Path(path)).with_region(None);
        cx.run(async move { ocr.recognize(Caller::default(), look).await }, move |text| Act::Read(name, text));
    }

    pub(crate) fn read(&mut self, name: &str, text: Result<Recognized, Failure>, cx: &mut Cx<Act>) {
        self.reading = false;
        let text = match text {
            Ok(recognized) => recognized.text,
            Err(failure) if failure.code == Failure::UNSUPPORTED => {
                self.cannot_read = true;
                return;
            }
            Err(failure) => {
                eprintln!("a history picture was not read: {failure}");
                String::new()
            }
        };
        if let Some(entry) = self.history.iter_mut().find(|entry| entry.name == name) {
            entry.text = Some(text.chars().take(MAX_TEXT).collect());
        }
        make_room(&mut self.history);
        self.read_next(cx);
    }
}

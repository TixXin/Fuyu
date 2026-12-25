use fuyu_plugin::view::{Banner, Button, Level, button};
use fuyu_plugin::{Cx, Failure};

use crate::deliver::{Delivered, Job, Success};
use crate::{Act, Screenshot, save};

const ID: &str = "card";
const READ_MS: u64 = 8_000;
const ERROR_MS: u64 = 8_000;
const UNKNOWN_CARD_SECONDS: u64 = 3;

fn parent(path: &str) -> String {
    path.rsplit_once('/').map_or(path, |(folder, _)| folder).to_owned()
}

impl Screenshot {
    fn show(&self, title: String, body: String, buttons: Vec<Button>, ttl_ms: u64, level: Level, cx: &mut Cx<Act>) {
        cx.banner(ID, &Banner { title, body, buttons, ttl_ms, level, ..Banner::default() });
    }

    pub(crate) fn notice(&self, key: &str, cx: &mut Cx<Act>) {
        let title = cx.t(key).to_owned();
        self.show(title, String::new(), Vec::new(), ERROR_MS, Level::default(), cx);
    }

    pub(crate) fn no_permission(&self, cx: &mut Cx<Act>) {
        let (title, body) = (cx.t("notice.noPermission").to_owned(), cx.t("notice.howToAllow").to_owned());
        self.show(title, body, Vec::new(), ERROR_MS, Level::default(), cx);
    }

    pub(crate) fn card(&self, key: &str, body: String, file: Option<String>, folder: Option<String>, cx: &mut Cx<Act>) {
        let seconds: Option<u64> = self.setting(cx, "cardSeconds");
        let seconds = seconds.unwrap_or(UNKNOWN_CARD_SECONDS);
        if seconds == 0 {
            return;
        }
        let mut buttons = Vec::new();
        if let Some(file) = file {
            buttons.push(button(cx.t("card.pin")).on(Act::PinFile(file)));
        }
        if let Some(folder) = folder {
            buttons.push(button(cx.t("card.folder")).on(Act::OpenFolder(folder)));
        }
        let title = cx.t(key).to_owned();
        self.show(title, body, buttons, seconds * 1000, Level::default(), cx);
    }

    fn save_failed(&mut self, session: u64, failure: &Failure, cx: &mut Cx<Act>) {
        eprintln!("the screenshot was not saved: {failure}");
        let key = if failure.code == save::BAD_FOLDER { "notice.saveFolder" } else { "notice.notSaved" };
        if self.current.as_ref().is_some_and(|(current, _)| *current == session) {
            let notice = cx.t(key).to_owned();
            self.go_on(session, notice, cx);
        } else {
            self.notice(key, cx);
        }
    }

    pub(crate) fn delivered(&mut self, delivered: Delivered, cx: &mut Cx<Act>) {
        let Delivered { session, job, entry, result } = delivered;
        if let Some(entry) = entry {
            self.history.retain(|known| known.name != entry.name);
            self.history.insert(0, entry);
            self.prune(cx);
            self.read_next(cx);
        }
        match result {
            Ok(Success::Copied { file }) => {
                if let Some(file) = file {
                    self.card("card.copied", String::new(), Some(file), None, cx);
                }
            }
            Ok(Success::Saved { path, file, copied }) => {
                self.close(session, cx);
                let key = if copied == Some(false) { "card.savedOnly" } else { "card.saved" };
                let folder = parent(&path);
                let pin = file.or_else(|| path.ends_with(".png").then(|| path.clone()));
                self.card(key, path, pin, Some(folder), cx);
            }
            Ok(Success::Pinned) => {}
            Ok(Success::Text { line: None, .. }) => self.notice("notice.noText", cx),
            Ok(Success::Text { line: Some(line), latin_missing }) => {
                let title = cx.t("notice.textCopied").to_owned();
                let mut body = line;
                if latin_missing && !self.told_latin {
                    self.told_latin = true;
                    body = format!("{body}\n{}", cx.t("notice.latinMissing"));
                }
                self.show(title, body, Vec::new(), READ_MS, Level::default(), cx);
            }
            Err(failure) => match job {
                Job::Save { .. } => self.save_failed(session, &failure, cx),
                Job::Copy => self.failed("notice.notCopied", &failure, cx),
                Job::Pin => self.failed("notice.notPinned", &failure, cx),
                Job::Text if failure.code == Failure::UNSUPPORTED => self.failed("notice.noLanguage", &failure, cx),
                Job::Text if failure.code == "text-not-copied" => self.failed("notice.textNotCopied", &failure, cx),
                Job::Text => self.failed("notice.notRead", &failure, cx),
            },
        }
    }

    pub(crate) fn failed(&self, key: &str, failure: &Failure, cx: &mut Cx<Act>) {
        eprintln!("{key}: {failure}");
        self.notice(key, cx);
    }
}

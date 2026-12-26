use fuyu_contracts_capture::actions::Place;
use fuyu_plugin::view::{Banner, Button, Level, List, Tone, button, icon, image, row_item};
use fuyu_plugin::{Cx, Failure, Node};

use crate::deliver::{Delivered, Job, Success};
use crate::history::{Entry, full_path};
use crate::{Act, Screenshot, save};

pub(crate) const ID: &str = "card";
const PICTURE: &str = "picture";
const THUMB_WIDTH: u32 = 72;
const THUMB_RATIO: f32 = 1.6;
const READ_MS: u64 = 8_000;
const ERROR_MS: u64 = 8_000;
const UNKNOWN_CARD_SECONDS: u64 = 3;

#[derive(Clone, Debug)]
pub struct CardInfo {
    pub title: String,
    pub body: String,
    pub file: Option<String>,
    pub history_name: Option<String>,
    pub folder: Option<String>,
    pub width: u32,
    pub height: u32,
    pub origin: save::Origin,
    pub tone: Tone,
    pub ttl_ms: u64,
}

fn inside<'a>(data_dir: &str, path: &'a str) -> Option<&'a str> {
    let data_dir = data_dir.replace('\\', "/");
    path.strip_prefix(data_dir.trim_end_matches('/'))?.strip_prefix('/')
}

fn parent(path: &str) -> String {
    path.rsplit_once('/').map_or(path, |(folder, _)| folder).to_owned()
}

impl Screenshot {
    fn show(&self, title: String, body: String, buttons: Vec<Button>, ttl_ms: u64, tone: Tone, cx: &mut Cx<Act>) {
        cx.banner(ID, &Banner::new().with_title(title).with_body(body).with_buttons(buttons).with_ttl_ms(ttl_ms).with_tone(tone).with_level(Level::default()));
    }

    pub(crate) fn notice(&mut self, key: &str, cx: &mut Cx<Act>) {
        self.card = None;
        let title = cx.t(key).to_owned();
        self.show(title, String::new(), Vec::new(), ERROR_MS, Tone::Plain, cx);
    }

    pub(crate) fn no_permission(&mut self, cx: &mut Cx<Act>) {
        let (title, body) = (cx.t("notice.noPermission").to_owned(), cx.t("notice.howToAllow").to_owned());
        self.card = None;
        self.show(title, body, Vec::new(), ERROR_MS, Tone::Plain, cx);
    }

    pub(crate) fn hide_card(&mut self, cx: &mut Cx<Act>) {
        self.card = None;
        cx.hide_banner(ID);
    }

    fn card_ttl_ms(&self, cx: &Cx<Act>) -> Option<u64> {
        let seconds: Option<u64> = self.setting(cx, "cardSeconds");
        let seconds = seconds.unwrap_or(UNKNOWN_CARD_SECONDS);
        (seconds > 0).then_some(seconds * 1000)
    }

    fn card_buttons(&self, card: &CardInfo, cx: &Cx<Act>) -> Vec<Button> {
        let mut buttons = Vec::new();
        if card.file.is_some() {
            for offered in self.actions.lock().for_place(Place::Card) {
                let mut made = button(&offered.action.title);
                if !offered.action.icon.is_empty() {
                    made = made.icon(&offered.action.icon);
                }
                buttons.push(made.on(Act::CardAction(offered.plugin, offered.action.id)));
            }
        }
        if let Some(folder) = &card.folder {
            buttons.push(button(cx.t("card.folder")).on(Act::OpenFolder(folder.clone())));
        }
        buttons
    }

    fn card_picture(&self, card: &CardInfo, cx: &Cx<Act>) -> Option<Box<Node>> {
        let kept = self.history.iter().find(|entry| Some(&entry.name) == card.history_name.as_ref());
        let path = full_path(cx.data_dir(), &kept.map(Entry::file).or_else(|| card.file.clone())?);
        let size = format!("{}×{}", card.width, card.height);
        let mut picture = row_item(PICTURE, size);
        picture = match inside(cx.data_dir(), &path) {
            Some(own) => picture.lead(image(format!("data:{own}"), cx.t("card.picture")).width(THUMB_WIDTH).ratio(THUMB_RATIO)),
            None => picture.lead(icon("image")),
        };
        let list = List::of(PICTURE, [picture.files([path])]).name(cx.t("card.picture")).on_dragged(Act::CardDragged);
        Some(Box::new(list.into()))
    }

    fn draw_card(&mut self, card: CardInfo, cx: &mut Cx<Act>) {
        let buttons = self.card_buttons(&card, cx);
        let content = self.card_picture(&card, cx);
        let (title, body, ttl_ms, tone) = (card.title.clone(), card.body.clone(), card.ttl_ms, card.tone);
        cx.banner(ID, &Banner::new().with_title(title).with_body(body).with_buttons(buttons).with_content(content).with_ttl_ms(ttl_ms).with_tone(tone));
        self.card = Some(card);
    }

    pub(crate) fn refresh_card_buttons(&mut self, cx: &mut Cx<Act>) {
        if let Some(card) = self.card.clone() {
            self.draw_card(card, cx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn card(
        &mut self,
        key: &str,
        body: String,
        file: Option<String>,
        history_name: Option<String>,
        folder: Option<String>,
        width: u32,
        height: u32,
        origin: save::Origin,
        cx: &mut Cx<Act>,
    ) {
        let Some(ttl_ms) = self.card_ttl_ms(cx) else {
            self.card = None;
            return;
        };
        let title = cx.t(key).to_owned();
        let card = CardInfo { title, body, file, history_name, folder, width, height, origin, tone: Tone::Plain, ttl_ms };
        self.draw_card(card, cx);
    }

    pub(crate) fn show_action_message(&mut self, message: String, fallback: Option<CardInfo>, cx: &mut Cx<Act>) {
        let ttl_ms = self.card_ttl_ms(cx).unwrap_or(READ_MS);
        if let Some(mut card) = self.card.clone().or(fallback) {
            card.title = message;
            card.tone = Tone::Plain;
            card.ttl_ms = ttl_ms;
            self.draw_card(card, cx);
        } else {
            self.card = None;
            self.show(message, String::new(), Vec::new(), ttl_ms, Tone::Plain, cx);
        }
    }

    pub(crate) fn show_action_problem(&mut self, problem: String, fallback: Option<CardInfo>, cx: &mut Cx<Act>) {
        if let Some(mut card) = self.card.clone().or(fallback) {
            card.title = problem;
            card.tone = Tone::Warn;
            card.ttl_ms = ERROR_MS;
            self.draw_card(card, cx);
        } else {
            self.card = None;
            self.show(problem, String::new(), Vec::new(), ERROR_MS, Tone::Warn, cx);
        }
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
        let Delivered { session, job, entry, width, height, origin, result, _guard } = delivered;
        let history_name = entry.as_ref().map(|item| item.name.clone());
        if let Some(entry) = entry {
            self.history.retain(|known| known.name != entry.name);
            self.history.insert(0, entry);
            self.prune(cx);
            self.read_next(cx);
        }
        match result {
            Ok(Success::Copied { file }) => {
                if let Some(file) = file {
                    self.card("card.copied", String::new(), Some(file), history_name, None, width, height, origin, cx);
                }
            }
            Ok(Success::Saved { path, file, copied }) => {
                self.close(session, cx);
                let key = if copied == Some(false) { "card.savedOnly" } else { "card.saved" };
                let folder = parent(&path);
                let chosen = file.or_else(|| Some(full_path(cx.data_dir(), &path)));
                self.card(key, path, chosen, history_name, Some(folder), width, height, origin, cx);
            }
            Ok(Success::NotSaved { failure, copied }) => {
                let key = if history_name.is_some() {
                    "notice.longKept"
                } else if copied {
                    "notice.longCopied"
                } else {
                    "notice.notSaved"
                };
                self.failed(key, &failure, cx);
            }
            Ok(Success::Text { line: None, .. }) => self.notice("notice.noText", cx),
            Ok(Success::Text { line: Some(line), latin_missing }) => {
                self.card = None;
                let title = cx.t("notice.textCopied").to_owned();
                let mut body = line;
                if latin_missing && !self.told_latin {
                    self.told_latin = true;
                    body = format!("{body}\n{}", cx.t("notice.latinMissing"));
                }
                self.show(title, body, Vec::new(), READ_MS, Tone::Plain, cx);
            }
            Err(failure) => match job {
                Job::Save { .. } | Job::Stitched => self.save_failed(session, &failure, cx),
                Job::Copy => self.failed("notice.notCopied", &failure, cx),
                Job::Text if failure.code == Failure::UNSUPPORTED => self.failed("notice.noLanguage", &failure, cx),
                Job::Text if failure.code == "text-not-copied" => self.failed("notice.textNotCopied", &failure, cx),
                Job::Text => self.failed("notice.notRead", &failure, cx),
            },
        }
    }

    pub(crate) fn failed(&mut self, key: &str, failure: &Failure, cx: &mut Cx<Act>) {
        eprintln!("{key}: {failure}");
        self.notice(key, cx);
    }
}

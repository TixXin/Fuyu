use fuyu_contracts_ai::direction::normalize;
use fuyu_contracts_ai::translator::MAX_CHARS;
use fuyu_contracts_island::{Hold, IslandV1};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::timer::{TimerV1, Wait};
use fuyu_system_input::clipboard::{ClipboardV1, Content, Write};

use crate::intake::Found;
use crate::secrets::looks_like_secret;
use crate::{Act, Answer, PAGE, Running, Service, Translation, Trouble, surface, window_surface};

pub const SOURCE: &str = "source";
const PAUSE_MS: u64 = 200;
const KEPT_MS: u64 = 3_600_000;
const MAX_FILLED: usize = 20_000;

#[derive(Default)]
pub struct Draft {
    pub input: String,
    pub output: String,
    pub trouble: Option<Trouble>,
    pub copied: bool,
    pub running: Option<Running>,
    pub(crate) translated: Option<String>,
    filling: u64,
    copying: u64,
    pause: Option<Running>,
    kept: Option<Running>,
    held: bool,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.input.trim().is_empty() && self.output.trim().is_empty()
    }

    fn halt(&mut self) {
        halt(&mut self.running);
    }
}

pub(crate) fn halt(running: &mut Option<Running>) {
    if let Some(running) = running.take() {
        running.stop.stop();
    }
}

impl Translation {
    pub(crate) fn opened(&mut self, cx: &mut Cx<Act>) {
        halt(&mut self.draft.kept);
        Self::look_at_services(cx);
        if self.draft.is_empty() && self.peek.shown && self.peek.has_text() {
            return self.take(cx);
        }
        if self.draft.is_empty() && cx.setting("pasteClipboardOnOpen") {
            self.fill(false, cx);
        }
    }

    pub(crate) fn fill(&mut self, by_hand: bool, cx: &mut Cx<Act>) {
        let id = self.next();
        self.draft.filling = id;
        let reader = Self::reader(cx);
        cx.run(async move { reader.copied(by_hand).await }, move |found| Act::Filled(id, by_hand, found));
    }

    pub(crate) fn filled(&mut self, id: u64, by_hand: bool, found: Found, cx: &mut Cx<Act>) {
        if id != self.draft.filling || (!by_hand && !self.draft.is_empty()) {
            return;
        }
        let trouble = match found {
            Found::Text(text) => {
                let keep_back = !by_hand && looks_like_secret(&text);
                self.load(text.chars().take(MAX_FILLED).collect(), String::new(), cx);
                if keep_back {
                    self.draft.translated = Some(self.draft.input.trim().to_owned());
                    self.wait_for_a_pause(cx);
                }
                return;
            }
            Found::Nothing => Trouble::Text("emptyClipboard"),
            Found::NoLanguage => Self::no_language(cx),
            Found::Failed(code) => {
                eprintln!("the clipboard was not read: {code}");
                Trouble::Text("emptyClipboard")
            }
        };
        if by_hand {
            self.draft.trouble = Some(trouble);
        }
    }

    pub(crate) fn load(&mut self, input: String, output: String, cx: &mut Cx<Act>) {
        self.draft.halt();
        self.draft.filling = 0;
        self.draft.translated = (!output.is_empty()).then(|| input.trim().to_owned());
        self.draft.trouble = None;
        self.draft.copied = false;
        cx.edit(&surface(), SOURCE, Edit::Set(input.clone()));
        cx.edit(&window_surface(), SOURCE, Edit::Set(input.clone()));
        self.draft.input = input;
        self.draft.output = output;
        self.sync_hold(cx);
        self.wait_for_a_pause(cx);
    }

    pub(crate) fn clear(&mut self, cx: &mut Cx<Act>) {
        self.load(String::new(), String::new(), cx);
    }

    pub(crate) fn typed(&mut self, text: String, cx: &mut Cx<Act>) {
        if text == self.draft.input {
            return;
        }
        self.draft.input = text;
        self.draft.trouble = None;
        self.draft.copied = false;
        self.sync_hold(cx);
        self.wait_for_a_pause(cx);
    }

    pub(crate) fn sync_hold(&mut self, cx: &mut Cx<Act>) {
        let wanted = cx.setting::<bool>("keepOpenWithContent") && !self.draft.is_empty();
        if wanted != self.draft.held {
            self.draft.held = wanted;
            let island = cx.service::<IslandV1>();
            let hold = Hold { page: PAGE.to_owned(), held: wanted };
            cx.send(async move { island.hold(Caller::default(), hold).await });
        }
    }

    pub(crate) fn turn(&mut self, next: Option<String>, cx: &mut Cx<Act>) {
        let Some(next) = next.map(|next| normalize(&next).to_owned()) else {
            return;
        };
        self.direction_touched = true;
        if next == self.direction {
            return;
        }
        self.direction = next;
        self.draft.halt();
        self.widget.halt();
        self.draft.translated = None;
        self.wait_for_a_pause(cx);
    }

    pub(crate) fn service_changed(&mut self, before: &Service, cx: &mut Cx<Act>) {
        if matches!(self.service, Service::Ready(_)) && *before != Service::Unknown {
            if matches!(self.draft.trouble, Some(Trouble::NotSetUp | Trouble::Refused(_) | Trouble::Text("off" | "noSettings"))) {
                self.draft.trouble = None;
            }
            self.draft.halt();
            self.widget.halt();
            self.draft.translated = None;
        }
        self.wait_for_a_pause(cx);
    }

    pub(crate) fn keep_draft(&mut self, cx: &mut Cx<Act>) {
        halt(&mut self.draft.kept);
        if self.draft.is_empty() {
            return;
        }
        let kept = Running::default();
        let timer = cx.service::<TimerV1>();
        let wait = kept.stop.until(async move { timer.wait(Caller::default(), Wait { millis: KEPT_MS }).await });
        cx.run(wait, |_| Act::Kept);
        self.draft.kept = Some(kept);
    }

    pub(crate) fn settings_stayed_shut(&mut self, failure: &Failure) {
        eprintln!("the settings did not open: {}", failure.code);
        halt(&mut self.draft.kept);
        self.draft.trouble = Some(Trouble::Text("noSettings"));
    }

    pub(crate) fn retry(&mut self, cx: &mut Cx<Act>) {
        self.service = Service::Unknown;
        Self::look_at_services(cx);
        self.translate(cx);
    }

    pub(crate) fn wait_for_a_pause(&mut self, cx: &mut Cx<Act>) {
        let text = self.draft.input.trim();
        let wanted = cx.setting::<bool>("autoTranslate")
            && !text.is_empty()
            && text.chars().count() <= MAX_CHARS
            && self.draft.translated.as_deref() != Some(text)
            && !matches!(self.service, Service::NotSetUp(_) | Service::Off);
        halt(&mut self.draft.pause);
        if wanted {
            let pause = Running { id: self.next(), ..Running::default() };
            let (timer, id) = (cx.service::<TimerV1>(), pause.id);
            let wait = pause.stop.until(async move { timer.wait(Caller::default(), Wait { millis: PAUSE_MS }).await });
            cx.run(wait, move |over| Act::Paused(id, matches!(over, Some(Ok(())))));
            self.draft.pause = Some(pause);
        }
    }

    pub(crate) fn paused(&mut self, id: u64, over: bool, cx: &mut Cx<Act>) {
        if self.draft.pause.as_ref().is_some_and(|pause| pause.id == id) {
            self.draft.pause = None;
            if over {
                self.translate(cx);
            }
        }
    }

    pub(crate) fn translate(&mut self, cx: &mut Cx<Act>) {
        self.draft.halt();
        self.draft.filling = 0;
        self.draft.output.clear();
        self.draft.copied = false;
        let text = self.draft.input.trim().to_owned();
        self.draft.trouble = match text.chars().count() {
            0 => Some(Trouble::Text("emptySource")),
            count if count > MAX_CHARS => Some(Trouble::Text("tooLong")),
            _ if self.not_set_up() => Some(Trouble::NotSetUp),
            _ => None,
        };
        if self.draft.trouble.is_none() {
            self.draft.translated = Some(text.clone());
            self.draft.running = Some(self.ask(text, cx, Act::Answered));
        }
        self.sync_hold(cx);
        self.wait_for_a_pause(cx);
    }

    pub(crate) fn answered(&mut self, id: u64, answer: Answer, cx: &mut Cx<Act>) {
        let current = self.draft.running.as_ref().is_some_and(|running| running.id == id);
        let Some(answer) = answer.filter(|_| current) else {
            return;
        };
        self.draft.running = None;
        match answer {
            Ok(translated) => self.draft.output = translated.text,
            Err(failure) => {
                eprintln!("a translation failed: {}", failure.code);
                self.draft.trouble = Some(Trouble::of(failure));
            }
        }
        self.sync_hold(cx);
    }

    pub(crate) fn copy(&mut self, cx: &mut Cx<Act>) {
        if self.draft.output.is_empty() {
            return;
        }
        let id = self.next();
        self.draft.copying = id;
        let clipboard = cx.service::<ClipboardV1>();
        let write = Write { content: Content::text(self.draft.output.clone()), unrecorded: false };
        cx.run(async move { clipboard.write(Caller::default(), write).await }, move |result| Act::Copied(id, result));
    }

    pub(crate) fn copied(&mut self, id: u64, result: &Result<(), Failure>) {
        if id != self.draft.copying || self.draft.output.is_empty() {
            return;
        }
        self.draft.copied = result.is_ok();
        self.draft.trouble = result.is_err().then_some(Trouble::Text("copyFailed"));
    }
}

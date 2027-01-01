use fuyu_contracts_ai::translation::Show;
use fuyu_contracts_ai::translator::MAX_CHARS;
use fuyu_plugin::Cx;
use fuyu_plugin::view::{Action, Banner, IconSource, Level, Line, Span, Tone};
use fuyu_system_desktop::apps::AppsV1;
use fuyu_system_input::selection::Selection;

use crate::draft::halt;
use crate::intake::Found;
use crate::{Act, Answer, PEEK, POINTER, RESULT, Running, Translation, Trouble};

pub const SHOWN_MS: u64 = 8_000;
const MAX_LINE: usize = 64;
const MAX_NOTE: usize = 160;

#[derive(Default)]
pub struct Peek {
    pub shown: bool,
    pub source: String,
    pub output: String,
    running: Option<Running>,
    from_screen: bool,
}

impl Peek {
    pub fn has_text(&self) -> bool {
        !self.source.is_empty()
    }
}

pub fn one_line(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        return line;
    }
    let mut cut: String = line.chars().take(most.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

impl Translation {
    pub(crate) fn no_language(cx: &Cx<Act>) -> Trouble {
        Trouble::Text(if cx.system() == "windows" { "noLanguage" } else { "failed" })
    }

    pub(crate) fn begin(&mut self, from_screen: bool, cx: &mut Cx<Act>) {
        halt(&mut self.peek.running);
        if self.peek.shown {
            Self::hide(cx);
        }
        self.peek = Peek { from_screen, ..Peek::default() };
    }

    pub(crate) fn selected(&mut self, selection: Selection, cx: &mut Cx<Act>) {
        if selection == Selection::Busy {
            return;
        }
        self.begin(false, cx);
        match selection {
            Selection::Text { text, .. } => self.peek_at(&text, cx),
            Selection::Elevated => self.tell(&Trouble::Text("elevated"), cx),
            Selection::Unsaved => self.tell(&Trouble::Text("unsaved"), cx),
            Selection::Unpermitted => self.tell(&Trouble::Text("unpermitted"), cx),
            Selection::Nothing => {
                let running = Running { id: self.next(), ..Running::default() };
                let (reader, apps) = (Self::reader(cx), cx.service::<AppsV1>());
                let id = running.id;
                cx.run(async move { reader.instead_of_a_selection(&*apps).await }, move |found| Act::Instead(id, found));
                self.peek.running = Some(running);
            }
            _ => {}
        }
    }

    pub(crate) fn begin_from_screen(&mut self, blob: u64, cx: &mut Cx<Act>) {
        self.begin(true, cx);
        let running = Running { id: self.next(), ..Running::default() };
        let (reader, id) = (Self::reader(cx), running.id);
        cx.run(async move { reader.picture(blob).await }, move |found| Act::Instead(id, found));
        self.peek.running = Some(running);
    }

    fn is_current(&self, id: u64) -> bool {
        self.peek.running.as_ref().is_some_and(|running| running.id == id)
    }

    pub(crate) fn instead(&mut self, id: u64, found: Found, cx: &mut Cx<Act>) {
        if !self.is_current(id) {
            return;
        }
        self.peek.running = None;
        match found {
            Found::Text(text) => self.peek_at(&text, cx),
            Found::Nothing => self.tell(&Trouble::Text("nothing"), cx),
            Found::NoLanguage => self.tell(&Self::no_language(cx), cx),
            Found::Failed(code) => {
                eprintln!("nothing was read to translate: {code}");
                self.tell(&Trouble::Text("unread"), cx);
            }
        }
    }

    pub(crate) fn peek_at(&mut self, text: &str, cx: &mut Cx<Act>) {
        let text = text.trim();
        if text.is_empty() {
            return self.tell(&Trouble::Text("nothing"), cx);
        }
        self.peek.source = text.to_owned();
        if self.not_set_up() {
            return self.tell(&Trouble::NotSetUp, cx);
        }
        if text.chars().count() > MAX_CHARS {
            return self.tell(&Trouble::Text("tooLong"), cx);
        }
        self.peek.running = Some(self.ask(text.to_owned(), cx, Act::Peeked));
    }

    pub(crate) fn peeked(&mut self, id: u64, answer: Answer, cx: &mut Cx<Act>) {
        let Some(answer) = answer.filter(|_| self.is_current(id)) else {
            return;
        };
        self.peek.running = None;
        match answer {
            Ok(translated) => self.finish(translated.text, cx),
            Err(failure) => {
                eprintln!("a translation failed: {}", failure.code);
                self.tell(&Trouble::of(failure), cx);
            }
        }
    }

    fn finish(&mut self, translated: String, cx: &mut Cx<Act>) {
        let line = Line::new().with_spans(vec![Span::new(one_line(&translated, MAX_LINE))]).with_level(Level::Active);
        let note = Self::by_pointer(cx).then(|| one_line(&translated, MAX_NOTE));
        self.peek.output = translated;
        match note {
            Some(note) => self.note(note, Tone::Accent, cx),
            None => self.show(line, cx),
        }
    }

    pub(crate) fn show_for_others(&mut self, show: Show, cx: &mut Cx<Act>) {
        self.begin(false, cx);
        match show.translated.filter(|translated| !translated.trim().is_empty()) {
            Some(translated) => {
                self.peek.source = show.text.trim().to_owned();
                self.finish(translated, cx);
            }
            None => self.peek_at(&show.text, cx),
        }
    }

    pub(crate) fn tell(&mut self, trouble: &Trouble, cx: &mut Cx<Act>) {
        let said = match trouble {
            Trouble::Text("off") if self.peek.from_screen => cx.t("say.offForScreen").to_owned(),
            trouble => trouble.say(cx),
        };
        if Self::by_pointer(cx) {
            return self.note(said, Tone::Warn, cx);
        }
        let line = Line::new()
            .with_spans(vec![Span::new(one_line(&said, MAX_LINE)).tone(Tone::Warn)])
            .with_level(Level::Urgent);
        self.show(line, cx);
    }

    fn show(&mut self, mut line: Line, cx: &mut Cx<Act>) {
        line.icon = Some(IconSource::Name("languages".to_owned()));
        line.ttl_ms = SHOWN_MS;
        if self.peek.has_text() {
            line.on = Action::of(&Act::Take);
        }
        self.peek.shown = true;
        cx.put_line(PEEK, &line);
    }

    pub(crate) fn take(&mut self, cx: &mut Cx<Act>) {
        if self.peek.has_text() {
            let (source, output) = (std::mem::take(&mut self.peek.source), std::mem::take(&mut self.peek.output));
            self.load(source, output, cx);
        }
        if std::mem::take(&mut self.peek.shown) {
            Self::hide(cx);
        }
    }

    fn hide(cx: &mut Cx<Act>) {
        cx.remove_line(PEEK);
        cx.hide_banner(RESULT);
    }

    fn note(&mut self, words: String, tone: Tone, cx: &mut Cx<Act>) {
        let mut banner = Banner::new()
            .with_title(words)
            .with_icon(Some(IconSource::Name("languages".to_owned())))
            .with_tone(tone)
            .with_ttl_ms(SHOWN_MS)
            .with_near_pointer(true);
        if self.peek.has_text() {
            banner.on = Action::of(&Act::Take);
        }
        self.peek.shown = true;
        cx.banner(RESULT, &banner);
    }

    fn by_pointer(cx: &Cx<Act>) -> bool {
        cx.setting::<String>("resultIn") == POINTER
    }
}

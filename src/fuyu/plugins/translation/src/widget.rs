use fuyu_contracts_ai::direction::{AUTO, languages_of};
use fuyu_contracts_ai::translator::MAX_CHARS;
use fuyu_contracts_island::{IslandV1, Open};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Align, Button, SendWhen, Size, Tone, button, column, icon, input, row, text};
use fuyu_plugin::{Cx, Env, Failure, Node};
use fuyu_system_input::clipboard::{ClipboardV1, Content, Write};

use crate::draft::halt;
use crate::peek::one_line;
use crate::{Act, Answer, PAGE, Running, Translation, Trouble};

pub const WIDGET: &str = "translate";
pub const WIDGET_INPUT: &str = "widgetSource";
const MAX_RESULT: usize = 80;

#[derive(Default)]
pub struct Widget {
    pub input: String,
    pub source: String,
    pub output: String,
    pub trouble: Option<Trouble>,
    pub copied: bool,
    pub running: Option<Running>,
    copying: u64,
}

impl Widget {
    pub(crate) fn halt(&mut self) {
        halt(&mut self.running);
    }
}

impl Translation {
    fn direction_label(&self, env: &Env) -> String {
        if self.direction == AUTO {
            return env.t("language.auto").to_owned();
        }
        let (source, target) = languages_of(&self.direction).unwrap_or((AUTO, AUTO));
        let from_key = if source == AUTO { "language.auto".to_owned() } else { format!("language.{source}") };
        let to_key = if target == AUTO { "language.autoTarget".to_owned() } else { format!("language.{target}") };
        format!("{} → {}", env.t(&from_key), env.t(&to_key))
    }

    pub(crate) fn widget(&self, env: &Env) -> Node {
        let head = row([
            Node::from(icon("languages").tone(Tone::Accent)),
            text(self.direction_label(env)).dim().size(Size::S).grow().lines(1).into(),
            Button::icon_only("external-link", env.t("widget.open")).ghost().on(Act::WidgetOpen).into(),
        ])
        .align(Align::Center)
        .gap(Size::Xs);
        let field = input(WIDGET_INPUT, env.t("widget.input"))
            .value(self.widget.input.clone())
            .placeholder(env.t("widget.placeholder"))
            .send(SendWhen::Every)
            .on(Act::WidgetTyped)
            .submit(Act::WidgetSubmit);
        let go = Button::icon_only("arrow-right", env.t("page.translate"))
            .primary()
            .busy(self.widget.running.is_some())
            .disabled(self.widget.input.trim().is_empty())
            .on(Act::WidgetTranslate);
        let entry = row([Node::from(column([field]).grow()), go.into()]).align(Align::Center).gap(Size::Xs);
        let mut parts: Vec<Node> = vec![head.into(), entry.into()];
        if self.widget.running.is_some() {
            parts.push(text(env.t("page.loading")).dim().size(Size::S).lines(1).into());
        } else if let Some(trouble) = &self.widget.trouble {
            parts.push(text(trouble.say(env)).tone(Tone::Danger).size(Size::S).lines(1).into());
        } else if !self.widget.output.trim().is_empty() {
            let shown = if self.widget.copied { env.t("page.copied").to_owned() } else { one_line(&self.widget.output, MAX_RESULT) };
            parts.push(button(shown).ghost().on(Act::WidgetCopy).into());
        }
        column(parts).gap(Size::Xs).into()
    }

    pub(crate) fn widget_typed(&mut self, text: String) {
        if text == self.widget.input {
            return;
        }
        self.widget.input = text;
        self.widget.trouble = None;
        self.widget.copied = false;
    }

    pub(crate) fn widget_translate(&mut self, cx: &mut Cx<Act>) {
        self.widget.halt();
        self.widget.output.clear();
        self.widget.copied = false;
        let text: String = self.widget.input.trim().chars().take(MAX_CHARS).collect();
        if text.is_empty() {
            return;
        }
        if self.not_set_up() {
            self.widget.trouble = Some(Trouble::NotSetUp);
            return;
        }
        self.widget.trouble = None;
        self.widget.source = text.clone();
        self.widget.running = Some(self.ask(text, cx, Act::WidgetAnswered));
    }

    pub(crate) fn widget_answered(&mut self, id: u64, answer: Answer) {
        let current = self.widget.running.as_ref().is_some_and(|running| running.id == id);
        let Some(answer) = answer.filter(|_| current) else {
            return;
        };
        self.widget.running = None;
        match answer {
            Ok(translated) => self.widget.output = translated.text,
            Err(failure) => {
                eprintln!("a widget translation failed: {}", failure.code);
                self.widget.trouble = Some(Trouble::of(failure));
            }
        }
    }

    pub(crate) fn widget_copy(&mut self, cx: &mut Cx<Act>) {
        if self.widget.output.is_empty() {
            return;
        }
        let id = self.next();
        self.widget.copying = id;
        let clipboard = cx.service::<ClipboardV1>();
        let write = Write { content: Content::text(self.widget.output.clone()), unrecorded: false };
        cx.run(async move { clipboard.write(Caller::default(), write).await }, move |result| Act::WidgetCopied(id, result));
    }

    pub(crate) fn widget_copied(&mut self, id: u64, result: &Result<(), Failure>) {
        if id != self.widget.copying || self.widget.output.is_empty() {
            return;
        }
        self.widget.copied = result.is_ok();
        self.widget.trouble = result.is_err().then_some(Trouble::Text("copyFailed"));
    }

    pub(crate) fn widget_open(&mut self, cx: &mut Cx<Act>) {
        if !self.widget.output.trim().is_empty() {
            self.load(self.widget.source.clone(), self.widget.output.clone(), cx);
        } else {
            let trimmed = self.widget.input.trim();
            if !trimmed.is_empty() {
                self.load(trimmed.to_owned(), String::new(), cx);
            }
        }
        let island = cx.service::<IslandV1>();
        cx.send(async move { island.open(Caller::default(), Open { page: PAGE.to_owned() }).await });
    }
}

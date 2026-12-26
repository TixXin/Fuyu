use fuyu_plugin::view::{
    Align, Button, Columns, EmptyKind, List, Look, Size, Tone, badge, button, column, empty, icon, input, markdown, row, row_item, text, toast,
};
use fuyu_plugin::{Env, Node};

use crate::actions::{
    MAX_ANSWER_DISPLAY_BYTES, MAX_QUOTE_DISPLAY, MAX_SENT_TEXT, MAX_STORED_TEXT, Problem, built_in_actions, take_bytes_safe, take_safe,
};
use crate::{Act, CaptureIssue, ResultView, RunState, TextActions};

pub const ACTIONS_LIST: &str = "actions";
pub const QUESTION_INPUT: &str = "question";
const NARROW_WIDTH: u32 = 340;

fn problem_message(problem: &Problem, env: &Env) -> String {
    match problem {
        Problem::NotConfigured { detail } if !detail.is_empty() => detail.clone(),
        Problem::NotConfigured { .. } => env.t("setup.notConfigured").to_owned(),
        Problem::AiOff => env.t("status.aiOff").to_owned(),
        Problem::CutOff => env.t("status.cutOff").to_owned(),
        Problem::Timeout => env.t("status.timeout").to_owned(),
        Problem::TooLongTranslate => env.t("status.tooLongTranslate").to_owned(),
        Problem::Failed { message } if !message.is_empty() => message.clone(),
        Problem::Failed { .. } => env.t("status.failed").to_owned(),
    }
}

impl TextActions {
    pub(crate) fn page(&self, env: &Env) -> Node {
        if self.selection.trim().is_empty() {
            return self.empty_page(env);
        }
        let mut parts: Vec<Node> = vec![self.quote_card(env)];
        let available = self.availability();
        let actions = built_in_actions(available);
        if actions.is_empty() {
            parts.push(empty(env.t("status.aiOff")).kind(EmptyKind::Failed).into());
        } else {
            let active_row = self.result.as_ref().and_then(|res| res.action).and_then(|action| action.row_id());
            let rows = actions.into_iter().map(|action| {
                let is_active = active_row == Some(action.id());
                let lead = icon(action.icon()).tone(if is_active { Tone::Accent } else { Tone::Plain });
                row_item(action.id(), env.t(action.label_key())).lead(lead).on(Act::Run(action))
            });
            let list = List::of(ACTIONS_LIST, rows)
                .name(env.t("page.actionsLabel"))
                .grid(Columns::Least(108.0))
                .look(Look::Tile)
                .gap(Size::Xs)
                .digits(0);
            parts.push(list.into());
        }
        if available.ai {
            parts.push(self.question_bar(env));
        }
        if self.needs_setup() && self.result.is_none() {
            parts.push(self.setup_card(env));
        }
        if let Some(result) = &self.result {
            parts.push(self.result_card(result, env));
        }
        if let Some(note) = &self.note {
            parts.push(toast(format!("note-{}", note.id), note.text.as_str()).tone(note.tone).seconds(3).gone(Act::NoteGone).into());
        }
        parts.push(text(env.t("page.hint")).dim().size(Size::Xs).into());
        column(parts).gap(Size::S).padded().into()
    }

    fn how_to(&self, env: &Env) -> String {
        let Some(keys) = &self.keys else {
            return env.t("page.nothingHint").to_owned();
        };
        match (&keys.open, &keys.explain) {
            (Some(open), Some(explain)) => env.tf("page.emptyHint", &[("open", &env.shortcut(open)), ("explain", &env.shortcut(explain))]),
            (Some(key), None) | (None, Some(key)) => env.tf("page.emptyHintOneKey", &[("key", &env.shortcut(key))]),
            (None, None) => env.t("page.emptyHintNoKey").to_owned(),
        }
    }

    fn empty_page(&self, env: &Env) -> Node {
        let content = match self.issue {
            CaptureIssue::None => empty(env.t("page.emptyTitle")).hint(self.how_to(env)).icon("text-cursor-input"),
            CaptureIssue::Nothing => empty(env.t("page.nothingTitle")).hint(env.t("page.nothingHint")).icon("text-cursor-input"),
            CaptureIssue::Elevated => empty(env.t("page.elevatedTitle"))
                .hint(env.t("page.elevatedHint"))
                .kind(EmptyKind::Denied)
                .icon("shield-alert"),
            CaptureIssue::Unsaved => empty(env.t("page.unsavedTitle"))
                .hint(env.t("page.unsavedHint"))
                .kind(EmptyKind::Failed)
                .icon("clipboard-x"),
            CaptureIssue::Unpermitted => empty(env.t("page.elevatedTitle"))
                .hint(env.t("page.unpermittedHint"))
                .kind(EmptyKind::Denied)
                .icon("shield-alert")
                .action(button(env.t("page.openSystemSettings")).on(Act::OpenSystemSettings)),
        };
        let mut parts: Vec<Node> = vec![content.into()];
        if let Some(note) = &self.note {
            parts.push(toast(format!("note-{}", note.id), note.text.as_str()).tone(note.tone).seconds(3).gone(Act::NoteGone).into());
        }
        column(parts).gap(Size::S).padded().into()
    }

    fn quote_card(&self, env: &Env) -> Node {
        let chars = self.selection.chars().count();
        let (preview, truncated) = take_safe(&self.selection, MAX_QUOTE_DISPLAY);
        let display = if truncated { format!("{preview}…") } else { preview.to_owned() };
        let head = row([
            Node::from(text(env.t("page.selected")).dim().size(Size::Xs).grow()),
            text(env.tf("page.charCount", &[("n", &chars)])).dim().size(Size::Xs).into(),
        ])
        .align(Align::Center)
        .gap(Size::S);
        let mut body = column([Node::from(head), text(display).lines(3).size(Size::S).into()]).gap(Size::Xs).card();
        if self.selection_cut {
            body = body.push(text(env.tf("page.selectionCut", &[("n", &MAX_STORED_TEXT)])).tone(Tone::Warn).size(Size::Xs));
        }
        body.into()
    }

    fn question_bar(&self, env: &Env) -> Node {
        let is_running = self.result.as_ref().is_some_and(|res| res.state == RunState::Running);
        let field = input(QUESTION_INPUT, env.t("page.questionLabel"))
            .value(self.question_draft.as_str())
            .placeholder(env.t("page.questionPlaceholder"))
            .on(Act::QuestionTyped)
            .submit(Act::QuestionSubmit);
        let send = button(env.t("page.askSend"))
            .icon("send")
            .primary()
            .busy(is_running)
            .disabled(self.question_draft.trim().is_empty())
            .on(Act::AskCustom);
        let mut bar = row([Node::from(field), send.into()]).gap(Size::S).align(Align::Center);
        bar.narrow = NARROW_WIDTH;
        bar.into()
    }

    fn setup_card(&self, env: &Env) -> Node {
        column([
            Node::from(text(env.t("setup.hint")).dim().size(Size::S)),
            row([button(env.t("setup.open")).icon("settings").primary().on(Act::OpenSettings)]).wrap().into(),
        ])
        .gap(Size::S)
        .card()
        .into()
    }

    fn result_card(&self, result: &ResultView, env: &Env) -> Node {
        let title = result.action.map_or_else(|| env.t("page.result"), |action| env.t(action.label_key()));
        let mut left: Vec<Node> = vec![text(title).bold().size(Size::S).into()];
        if let Some(local) = result.local {
            let (key, tone) = if local { ("page.local", Tone::Good) } else { ("page.cloud", Tone::Info) };
            left.push(badge(env.t(key)).tone(tone).into());
        }
        let mut right: Vec<Node> = Vec::new();
        if result.state == RunState::Running {
            right.push(button(env.t("page.stop")).icon("square").ghost().on(Act::StopRun).into());
        } else {
            if !result.text.is_empty() {
                let is_copied = self.copied_answer.as_deref() == Some(result.text.as_str());
                let (icon_name, label_key) = if is_copied { ("check", "page.copied") } else { ("copy", "page.copy") };
                right.push(button(env.t(label_key)).icon(icon_name).ghost().on(Act::Copy).into());
            }
            right.push(Button::icon_only("x", env.t("page.clear")).on(Act::Clear).into());
        }
        let head = row([
            Node::from(row(left).align(Align::Center).gap(Size::Xs).grow()),
            row(right).align(Align::Center).gap(Size::Xs).into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap();
        let mut parts: Vec<Node> = vec![head.into()];
        if !result.text.is_empty() {
            let (shown, cut) = take_bytes_safe(&result.text, MAX_ANSWER_DISPLAY_BYTES);
            let shown = if cut { format!("{shown}…") } else { shown.to_owned() };
            let is_md = result.action.is_none_or(|action| action.is_markdown());
            if is_md {
                parts.push(markdown(shown).writing(result.state == RunState::Running).into());
            } else {
                let mut plain = text(shown);
                plain.selectable = true;
                parts.push(plain.into());
            }
        } else if result.state == RunState::Running {
            parts.push(text(env.t("page.working")).dim().size(Size::S).into());
        }
        if let Some(problem) = &result.problem {
            parts.push(text(problem_message(problem, env)).tone(Tone::Danger).size(Size::S).into());
            let mut actions: Vec<Button> = Vec::new();
            if matches!(problem, Problem::NotConfigured { .. }) {
                actions.push(button(env.t("setup.open")).icon("settings").primary().on(Act::OpenSettings));
            }
            if !matches!(problem, Problem::TooLongTranslate) {
                actions.push(button(env.t("page.retry")).icon("rotate-cw").on(Act::Retry));
            }
            if !actions.is_empty() {
                parts.push(row(actions).gap(Size::S).wrap().into());
            }
        }
        if result.state == RunState::Done && result.sent_cut {
            parts.push(text(env.tf("page.sentCut", &[("n", &MAX_SENT_TEXT)])).dim().size(Size::Xs).into());
        }
        column(parts).gap(Size::S).card().into()
    }
}

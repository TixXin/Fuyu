use fuyu_plugin::view::{
    Align, Button, EmptyKind, SendWhen, Size, Tone, badge, button, column, empty, image, markdown,
    menu, menu_item, row, text, textarea, toast,
};
use fuyu_plugin::{Env, Node};

use crate::capture::{ShotSource, ShotStage};
use crate::conversation::{AskFailure, Turn, TurnState, with_passage};
use crate::grapheme::{char_count, cut_whole};
use crate::{Act, AskPlugin, INPUT, ServiceState};

pub const NARROW_WIDTH: u32 = 420;
pub const MAX_VISIBLE_TURNS: usize = 16;
const MAX_TYPED_CHARS: u32 = 20_000;
const MAX_SHOWN_QUESTION_CHARS: usize = 1_600;
const MAX_SHOWN_ANSWER_CHARS: usize = 3_600;
const MAX_NEWEST_ANSWER_BYTES: usize = 110 * 1024;
const MAX_CHAT_BYTES: usize = 150 * 1024;
const LEAST_ANSWER_BYTES: usize = 2 * 1024;

fn written_bytes(text: &str) -> usize {
    text.bytes()
        .map(|byte| match byte {
            b'"' | b'\\' | b'\n' | b'\r' | b'\t' => 2,
            0..0x20 => 6,
            _ => 1,
        })
        .sum()
}

fn cut_to_bytes(text: &str, most: usize) -> &str {
    let mut room = most;
    let cut = text.char_indices().find(|(at, one)| {
        let size = written_bytes(&text[*at..*at + one.len_utf8()]);
        let full = size > room;
        room = room.saturating_sub(size);
        full
    });
    match cut {
        Some((at, _)) => cut_whole(text, char_count(&text[..at])),
        None => text,
    }
}

fn shown_answers(turns: &[Turn]) -> Vec<&str> {
    let mut room = MAX_CHAT_BYTES;
    let mut shown = Vec::new();
    for turn in turns.iter().rev().take(MAX_VISIBLE_TURNS) {
        let question = cut_whole(&turn.question, MAX_SHOWN_QUESTION_CHARS);
        room = room.saturating_sub(written_bytes(question));
        let answer = if shown.is_empty() {
            cut_to_bytes(&turn.answer, MAX_NEWEST_ANSWER_BYTES.min(room))
        } else if room < LEAST_ANSWER_BYTES {
            break;
        } else {
            cut_to_bytes(cut_whole(&turn.answer, MAX_SHOWN_ANSWER_CHARS), room)
        };
        room = room.saturating_sub(written_bytes(answer));
        shown.push(answer);
    }
    shown.reverse();
    shown
}

fn provider_name(engine: &str, env: &Env) -> String {
    let key = format!("provider.{engine}");
    let found = env.t(&key);
    if found == key || found.is_empty() {
        engine.to_owned()
    } else {
        found.to_owned()
    }
}

fn failure_nodes(failure: &AskFailure, env: &Env) -> Vec<Node> {
    let message = match failure {
        AskFailure::NotConfigured => env.t("setup.notConfigured").to_owned(),
        AskFailure::AiOff => env.t("setup.aiOff").to_owned(),
        AskFailure::Setup(said) | AskFailure::Failed(said) => {
            if said.trim().is_empty() {
                env.t("say.failed").to_owned()
            } else {
                said.clone()
            }
        }
    };
    let tone = if matches!(failure, AskFailure::NotConfigured) {
        Tone::Warn
    } else {
        Tone::Danger
    };
    let mut nodes = vec![Node::from(text(message).tone(tone))];
    if failure.needs_settings() {
        nodes.push(
            row([button(env.t("setup.open"))
                .icon("settings")
                .primary()
                .on(Act::OpenSettings)])
            .into(),
        );
    }
    nodes
}

impl AskPlugin {
    pub(crate) fn page(&self, width: u32, env: &Env) -> Node {
        let narrow = width > 0 && width < NARROW_WIDTH;
        let mut parts = Vec::new();
        parts.push(self.top_bar(narrow, env));
        if let Some(shot) = &self.shot {
            parts.push(self.shot_card(shot, narrow, env));
        }
        parts.push(self.input_box(narrow, env));
        if !self.passage.is_empty() {
            parts.push(self.passage_bar(env));
        }
        if self.turns.is_empty() && self.shot.is_none() {
            parts.push(self.empty_or_setup(env));
        } else if !self.turns.is_empty() {
            parts.extend(self.turn_cards(narrow, env));
        }
        if !self.queue.is_empty() {
            parts.push(self.queue_card(env));
        }
        if self.trimmed {
            parts.push(text(env.t("page.turnsTrimmed")).dim().size(Size::S).into());
        }
        if !narrow && !self.turns.is_empty() {
            parts.push(text(env.t("page.hint")).dim().size(Size::Xs).into());
        }
        if let Some(note) = &self.notice {
            parts.push(
                toast(format!("note-{}", note.id), note.text.as_str())
                    .tone(note.tone)
                    .seconds(3)
                    .gone(Act::NoticeGone(note.id))
                    .into(),
            );
        }
        let page = column(parts).padded().gap(Size::S);
        if self.editing_turn.is_some() || self.editing_queued.is_some() {
            page.on_escape(Act::CancelEdits).into()
        } else {
            page.into()
        }
    }

    fn top_bar(&self, narrow: bool, env: &Env) -> Node {
        let mut items = vec![Node::from(text(env.t("page.title")).bold().grow())];
        if let Some(local) = self.source_local() {
            let label = env.t(if local { "page.local" } else { "page.cloud" });
            let tone = if local { Tone::Good } else { Tone::Info };
            items.push(badge(label).tone(tone).into());
        }
        items.push(
            Button::icon_only("clipboard-paste", env.t("page.paste"))
                .ghost()
                .on(Act::Paste)
                .into(),
        );
        items.push(
            Button::icon_only("scan-search", env.t("page.screen"))
                .ghost()
                .on(Act::PickScreen)
                .into(),
        );
        if !self.turns.is_empty() || self.shot.is_some() || !self.queue.is_empty() {
            if narrow {
                items.push(
                    Button::icon_only("rotate-ccw", env.t("page.restart"))
                        .ghost()
                        .on(Act::Restart)
                        .into(),
                );
            } else {
                items.push(
                    button(env.t("page.restart"))
                        .icon("rotate-ccw")
                        .ghost()
                        .on(Act::Restart)
                        .into(),
                );
            }
        }
        if !self.consented.is_empty() {
            items.push(
                menu(
                    env.t("page.more"),
                    [menu_item("reset-consents", env.t("page.resetConsents"))
                        .icon("shield-off")
                        .on(Act::ResetConsents)],
                )
                .size(Size::S)
                .into(),
            );
        }
        row(items).align(Align::Center).gap(Size::Xs).wrap().into()
    }

    fn input_box(&self, narrow: bool, env: &Env) -> Node {
        let busy = self.is_busy();
        let shot_ready = self
            .shot
            .as_ref()
            .is_some_and(|shot| matches!(shot.stage, ShotStage::Ready(_)));
        let shot_blocking = self.shot.is_some() && !shot_ready;
        let placeholder = if busy {
            env.t("page.queuePlaceholder")
        } else if shot_ready && self.turns.is_empty() {
            env.t("shot.placeholder")
        } else if !self.turns.is_empty() {
            env.t("page.followUp")
        } else {
            env.t("page.placeholder")
        };
        let room = u32::from(!shot_blocking);
        let area = textarea(INPUT, env.t("page.input"))
            .value(self.draft.as_str())
            .placeholder(placeholder)
            .lines(1, if narrow { 3 } else { 5 })
            .max_chars(MAX_TYPED_CHARS)
            .send(SendWhen::Every)
            .enter_submits()
            .autofocus()
            .disabled(shot_blocking)
            .pictures(room)
            .on(Act::Typed)
            .submit(Act::Submit)
            .on_pictures(Act::PastedPictures);
        let can_send = !shot_blocking
            && (!self.draft.trim().is_empty()
                || !self.passage.is_empty()
                || (shot_ready && self.turns.is_empty() && !busy));
        let send_label = env.t(if busy { "page.queueSend" } else { "page.send" });
        let send_btn: Node = if narrow {
            Button::icon_only("arrow-up", send_label)
                .primary()
                .disabled(!can_send)
                .on(Act::SendClicked)
                .into()
        } else {
            button(send_label)
                .icon("arrow-up")
                .primary()
                .disabled(!can_send)
                .on(Act::SendClicked)
                .into()
        };
        column([
            Node::from(area),
            row([send_btn]).align(Align::End).into(),
        ])
        .gap(Size::Xs)
        .into()
    }

    fn passage_bar(&self, env: &Env) -> Node {
        let (_, taken) = with_passage(&self.draft, &self.passage);
        let info = if taken > 0 {
            text(env.tf("passage.some", &[("n", &taken)]))
                .dim()
                .size(Size::S)
                .grow()
        } else {
            text(env.t("passage.none"))
                .tone(Tone::Warn)
                .size(Size::S)
                .grow()
        };
        let remove = Button::icon_only("x", env.t("passage.remove"))
            .ghost()
            .on(Act::ClearPassage);
        row([Node::from(info), remove.into()])
            .align(Align::Center)
            .gap(Size::Xs)
            .card()
            .into()
    }

    fn empty_or_setup(&self, env: &Env) -> Node {
        match &self.service {
            ServiceState::Broken(failure) => column(failure_nodes(failure, env))
                .gap(Size::S)
                .card()
                .into(),
            ServiceState::Unknown | ServiceState::Ready { .. } => empty(env.t("page.empty"))
                .icon("message-circle-question")
                .hint(env.t("page.emptyHint"))
                .into(),
        }
    }

    fn shot_card(&self, shot: &crate::capture::ShotSession, narrow: bool, env: &Env) -> Node {
        let head = row([
            Node::from(text(env.t("shot.title")).bold().size(Size::S).grow()),
            Button::icon_only("x", env.t("shot.clear"))
                .ghost()
                .on(Act::ClearShot)
                .into(),
        ])
        .align(Align::Center);
        let mut body = vec![Node::from(head)];
        match &shot.stage {
            ShotStage::Checking { .. } => {
                body.push(
                    empty(env.t("shot.checking"))
                        .kind(EmptyKind::Loading)
                        .into(),
                );
            }
            ShotStage::Reading { .. } => {
                body.push(empty(env.t("shot.reading")).kind(EmptyKind::Loading).into());
            }
            ShotStage::Setup(failure) => {
                body.extend(failure_nodes(failure, env));
            }
            ShotStage::Nothing => {
                body.push(text(env.t("shot.nothing")).tone(Tone::Warn).into());
            }
            ShotStage::Unreadable {
                no_language,
                detail,
            } => {
                let words = if *no_language && env.system() == "windows" {
                    env.t("shot.noLanguage").to_owned()
                } else if detail.trim().is_empty() {
                    env.t("shot.unreadable").to_owned()
                } else {
                    format!("{}: {detail}", env.t("shot.unreadable"))
                };
                body.push(text(words).tone(Tone::Danger).into());
            }
            ShotStage::Consent { engine, host, .. } => {
                let who = host
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .map_or_else(|| provider_name(engine, env), str::to_owned);
                body.push(
                    text(env.tf("shot.consentTitle", &[("service", &who)]))
                        .bold()
                        .into(),
                );
                body.push(text(env.t("shot.consentBody")).dim().size(Size::S).into());
                body.push(
                    row([
                        button(env.t("shot.consentAllow"))
                            .primary()
                            .on(Act::AllowShotImage),
                        button(env.t("shot.consentTextOnly")).on(Act::ShotTextOnly),
                    ])
                    .gap(Size::S)
                    .wrap()
                    .into(),
                );
            }
            ShotStage::Ready(source) => {
                match source {
                    ShotSource::Image { blob } => {
                        let thumb = image(format!("blob:{blob}"), env.t("shot.preview"))
                            .width(if narrow { 56 } else { 72 })
                            .contain();
                        body.push(
                            row([
                                Node::from(thumb),
                                text(env.t("shot.sentImage")).dim().size(Size::S).grow().into(),
                            ])
                            .align(Align::Center)
                            .gap(Size::S)
                            .into(),
                        );
                    }
                    ShotSource::Text { chars, .. } => {
                        body.push(
                            text(env.tf("shot.sentText", &[("n", chars)]))
                                .dim()
                                .size(Size::S)
                                .into(),
                        );
                    }
                }
                if self.turns.is_empty() {
                    body.push(
                        row([
                            button(env.t("shot.presetTable"))
                                .disabled(self.is_busy())
                                .on(Act::PresetTable),
                            button(env.t("shot.presetLatex"))
                                .disabled(self.is_busy())
                                .on(Act::PresetLatex),
                        ])
                        .gap(Size::S)
                        .wrap()
                        .into(),
                    );
                }
            }
        }
        column(body).gap(Size::Xs).card().into()
    }

    fn turn_cards(&self, narrow: bool, env: &Env) -> Vec<Node> {
        let mut nodes = Vec::new();
        let answers = shown_answers(&self.turns);
        let start = self.turns.len() - answers.len();
        if start > 0 {
            nodes.push(
                text(env.tf("page.olderHidden", &[("n", &start)]))
                    .dim()
                    .size(Size::Xs)
                    .into(),
            );
        }
        let last_id = self.turns.last().map(|turn| turn.id);
        for (turn, answer) in self.turns[start..].iter().zip(answers) {
            nodes.push(self.turn_card(turn, answer, Some(turn.id) == last_id, narrow, env));
        }
        nodes
    }

    fn turn_card(
        &self,
        turn: &Turn,
        shown: &str,
        is_last: bool,
        narrow: bool,
        env: &Env,
    ) -> Node {
        let mut items = Vec::new();
        if self.editing_turn == Some(turn.id) {
            let box_key = format!("edit-turn-{}", turn.id);
            let field = fuyu_plugin::view::input(box_key, env.t("page.editQuestion"))
                .value(self.turn_draft.as_str())
                .send(SendWhen::Every)
                .on(Act::EditTurnTyped)
                .submit(Act::CommitTurnEdit(turn.id));
            let controls = row([
                button(env.t("page.resend"))
                    .primary()
                    .disabled(self.turn_draft.trim().is_empty())
                    .on(Act::CommitTurnEdit(turn.id)),
                button(env.t("page.cancel")).on(Act::CancelTurnEdit),
            ])
            .gap(Size::Xs)
            .wrap();
            items.push(Node::from(field));
            items.push(controls.into());
        } else {
            let shown_q = cut_whole(&turn.question, MAX_SHOWN_QUESTION_CHARS);
            items.push(
                row([
                    Node::from(text(shown_q).bold().grow()),
                    Button::icon_only("pencil", env.t("page.editQuestion"))
                        .ghost()
                        .on(Act::StartTurnEdit(turn.id))
                        .into(),
                ])
                .align(Align::Center)
                .gap(Size::Xs)
                .into(),
            );
        }
        if !turn.answer.is_empty() {
            items.push(
                markdown(shown)
                    .writing(turn.state == TurnState::Asking)
                    .into(),
            );
            if shown.len() < turn.answer.len() {
                let mut note = vec![Node::from(
                    text(env.t("page.answerCut")).dim().size(Size::Xs).grow(),
                )];
                if !is_last {
                    note.push(
                        Button::icon_only("copy", env.t("page.copy"))
                            .ghost()
                            .on(Act::Copy(turn.id))
                            .into(),
                    );
                }
                items.push(row(note).align(Align::Center).gap(Size::Xs).into());
            }
        } else if turn.state == TurnState::Asking {
            items.push(text(env.t("page.thinking")).dim().size(Size::S).into());
        }
        if turn.state == TurnState::Failed
            && let Some(failure) = &turn.failure
        {
            items.extend(failure_nodes(failure, env));
        }
        if turn.state == TurnState::Done && is_last {
            items.push(Self::answer_actions(turn, self.shot.is_some(), narrow, env));
        }
        column(items).gap(Size::Xs).card().into()
    }

    fn answer_actions(turn: &Turn, in_shot: bool, narrow: bool, env: &Env) -> Node {
        let (copy_icon, copy_key) = if turn.copied {
            ("check", "page.copied")
        } else {
            ("copy", "page.copy")
        };
        let mut buttons: Vec<Button> = Vec::new();
        if narrow {
            buttons.push(
                Button::icon_only("square-check", env.t("page.saveTodo"))
                    .ghost()
                    .on(Act::SaveTodo(turn.id)),
            );
            if !in_shot {
                buttons.push(
                    Button::icon_only("notebook-pen", env.t("page.saveNote"))
                        .ghost()
                        .on(Act::SaveNote(turn.id)),
                );
            }
            buttons.push(
                Button::icon_only(copy_icon, env.t(copy_key))
                    .ghost()
                    .on(Act::Copy(turn.id)),
            );
        } else {
            buttons.push(
                button(env.t("page.saveTodo"))
                    .icon("square-check")
                    .ghost()
                    .on(Act::SaveTodo(turn.id)),
            );
            if !in_shot {
                buttons.push(
                    button(env.t("page.saveNote"))
                        .icon("notebook-pen")
                        .ghost()
                        .on(Act::SaveNote(turn.id)),
                );
            }
            buttons.push(
                button(env.t(copy_key))
                    .icon(copy_icon)
                    .ghost()
                    .on(Act::Copy(turn.id)),
            );
        }
        row(buttons).gap(Size::Xs).wrap().into()
    }

    fn queue_card(&self, env: &Env) -> Node {
        let busy = self.is_busy();
        let mut rows: Vec<Node> = Vec::with_capacity(self.queue.len());
        for item in &self.queue {
            if self.editing_queued == Some(item.id) {
                let key = format!("edit-queue-{}", item.id);
                let field = fuyu_plugin::view::input(key, env.t("queue.edit"))
                    .value(self.queued_draft.as_str())
                    .send(SendWhen::Every)
                    .on(Act::EditQueuedTyped)
                    .submit(Act::CommitQueuedEdit(item.id));
                let actions = row([
                    button(env.t("page.save"))
                        .primary()
                        .on(Act::CommitQueuedEdit(item.id)),
                    button(env.t("page.cancel")).on(Act::CancelQueuedEdit),
                ])
                .gap(Size::Xs)
                .wrap();
                rows.push(
                    column([
                        Node::from(badge(env.t("queue.tag")).tone(Tone::Info)),
                        field.into(),
                        actions.into(),
                    ])
                    .gap(Size::Xs)
                    .into(),
                );
            } else {
                let shown = cut_whole(&item.text, MAX_SHOWN_QUESTION_CHARS);
                let mut line = vec![
                    Node::from(badge(env.t("queue.tag")).tone(Tone::Info)),
                    text(shown).grow().into(),
                ];
                if !busy {
                    line.push(
                        Button::icon_only("arrow-up", env.t("queue.sendNow"))
                            .ghost()
                            .on(Act::SendQueuedNow(item.id))
                            .into(),
                    );
                }
                line.push(
                    Button::icon_only("pencil", env.t("queue.edit"))
                        .ghost()
                        .on(Act::StartQueuedEdit(item.id))
                        .into(),
                );
                line.push(
                    Button::icon_only("x", env.t("queue.remove"))
                        .ghost()
                        .on(Act::RemoveQueued(item.id))
                        .into(),
                );
                rows.push(row(line).align(Align::Center).gap(Size::Xs).into());
            }
        }
        column(rows)
            .title(env.t("queue.title"))
            .gap(Size::Xs)
            .card()
            .into()
    }
}

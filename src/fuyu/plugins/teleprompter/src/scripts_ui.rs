use fuyu_plugin::view::{
    Align, List, Node, Size, Tone, badge, button, column, input, menu, menu_item, row, row_item, text, textarea,
};
use fuyu_plugin::{Env, Row};

use crate::model::{
    MAX_BODY_CHARS, MAX_SCRIPTS, MAX_TITLE_CHARS, count_script_units, estimate_duration_sec, fits_without_scrolling,
    format_duration,
};
use crate::{Act, BODY_INPUT, Notice, SCRIPTS_LIST, TITLE_INPUT, Teleprompter};

pub fn notice_node(state: &Teleprompter, env: &Env) -> Option<Node> {
    let notice = state.notice.as_ref()?;
    let (msg, tone) = match notice {
        Notice::SaveFailed(reason) => (env.tf("error.saveFailed", &[("reason", reason)]), Tone::Danger),
        Notice::FileUnreadable => (env.t("error.unreadableHint").to_owned(), Tone::Danger),
        Notice::TooLarge => (env.t("error.tooLarge").to_owned(), Tone::Danger),
        Notice::RecoveredBackup => (env.t("error.recoveredBackup").to_owned(), Tone::Warn),
        Notice::CorruptEmpty => (env.t("error.corruptEmpty").to_owned(), Tone::Warn),
        Notice::LegacyUnreadable => (env.t("error.legacyUnreadable").to_owned(), Tone::Warn),
    };
    Some(text(msg).tone(tone).size(Size::S).into())
}

fn script_rows(state: &Teleprompter, env: &Env) -> Vec<Row> {
    let settings = state.effective_settings(env);
    let active_id = state.active_script().map(|item| item.id.as_str());
    let total = state.scripts.len();
    state
        .scripts
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let is_active = Some(item.id.as_str()) == active_id;
            let words = count_script_units(&item.body);
            let seconds = estimate_duration_sec(&item.body, &settings);
            let length = if fits_without_scrolling(&item.body, seconds) {
                env.t("meta.noScroll").to_owned()
            } else {
                env.tf("meta.est", &[("dur", &format_duration(seconds))])
            };
            let meta = format!("{} · {}", env.tf("meta.words", &[("n", &words)]), length);
            let row_menu = menu(
                "",
                [
                    menu_item("select", env.t("action.setActive")).icon("check").on(Act::SelectRow),
                    menu_item("edit", env.t("action.edit")).icon("pencil").on(Act::EditRow),
                    menu_item("up", env.t("action.moveUp")).icon("arrow-up").disabled(idx == 0).on(Act::MoveRow(-1)),
                    menu_item("down", env.t("action.moveDown"))
                        .icon("arrow-down")
                        .disabled(idx + 1 >= total)
                        .on(Act::MoveRow(1)),
                    menu_item("remove", env.t("action.remove")).icon("trash-2").danger().on(Act::RemoveRow),
                ],
            );
            let mut built = row_item(item.id.as_str(), item.title.as_str())
                .meta(text(meta).dim().size(Size::S))
                .on(Act::Select(item.id.clone()))
                .menu(row_menu);
            if is_active {
                built = built.trail(badge(env.t("meta.active")).tone(Tone::Accent));
            }
            built
        })
        .collect()
}

pub fn manager_body(state: &Teleprompter, env: &Env, show_voice_note: bool) -> Node {
    let mut parts: Vec<Node> = vec![text(env.t("scripts.hint")).dim().size(Size::S).into()];
    if let Some(note) = notice_node(state, env) {
        parts.push(note);
    }

    if !state.scripts.is_empty() {
        let list = List::of(SCRIPTS_LIST, script_rows(state, env))
            .name(env.t("scripts.listName"))
            .sorts(Act::Reorder);
        parts.push(list.into());
    }

    if let Some(editor) = &state.editor {
        let mut title_field = input(TITLE_INPUT, env.t("form.titleLabel"))
            .value(editor.title.as_str())
            .placeholder(env.t("form.titlePlaceholder"))
            .on(Act::DraftTitle);
        title_field.max_chars = MAX_TITLE_CHARS as u32;
        let mut form_col = column([
            Node::from(title_field),
            textarea(BODY_INPUT, env.t("form.bodyLabel"))
                .value(editor.body.as_str())
                .placeholder(env.t("form.bodyPlaceholder"))
                .lines(4, 10)
                .max_chars(MAX_BODY_CHARS as u32)
                .on(Act::DraftBody)
                .into(),
        ])
        .gap(Size::S)
        .card();
        if !editor.error.is_empty() {
            form_col = form_col.push(text(editor.error.as_str()).tone(Tone::Danger).size(Size::S));
        }
        let buttons = row([
            button(env.t("action.cancel")).disabled(state.saving).on(Act::CancelEdit),
            button(env.t("action.save")).primary().busy(state.saving).on(Act::SaveScript),
        ])
        .gap(Size::S)
        .wrap();
        form_col = form_col.push(buttons);
        parts.push(form_col.into());
    } else {
        let full = state.scripts.len() >= MAX_SCRIPTS;
        let mut actions = row([Node::from(
            button(env.t("action.addScript"))
                .icon("plus")
                .primary()
                .disabled(full || state.file_locked)
                .on(Act::StartAdd),
        )])
        .gap(Size::S)
        .align(Align::Center)
        .wrap();
        if let Some(active) = state.active_script() {
            actions = actions.push(
                button(env.t("action.editActive"))
                    .icon("pencil")
                    .disabled(state.file_locked)
                    .on(Act::StartEdit(active.id.clone())),
            );
        }
        if state.scripts.is_empty() && state.loaded && !state.file_locked {
            actions = actions.push(button(env.t("action.restoreSample")).on(Act::RestoreSample));
        }
        if state.file_locked {
            actions = actions.push(button(env.t("action.retry")).icon("refresh-cw").on(Act::RetryLoad));
        }
        if full {
            actions = actions.push(text(env.tf("scripts.max", &[("max", &MAX_SCRIPTS)])).dim().size(Size::S));
        }
        parts.push(actions.into());
    }

    if show_voice_note {
        let voice = column([Node::from(text(env.t("voice.note")).dim().size(Size::S))])
            .title(env.t("voice.title"))
            .card();
        parts.push(voice.into());
    }

    column(parts).gap(Size::S).padded().into()
}

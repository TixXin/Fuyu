use fuyu_contracts_clipboard::Kind;
use fuyu_plugin::view::{List, Size, Tone, button, column, input, row, row_item, text, textarea};
use fuyu_plugin::{Env, Node};

use crate::item::{Item, head};
use crate::page::{picture, title};
use crate::paste::Ask;
use crate::reading;
use crate::{Act, EDIT_INPUT, Editing, NOTE_INPUT, Screen};

const DETAIL_BYTES: usize = 4_000;
const PEEK_BYTES: usize = 800;
const PICTURE_TALLEST: u32 = 240;

fn ways(item: &Item, popup: bool, env: &Env) -> Vec<Node> {
    let id = item.id.clone();
    let paste = |label: &str, ask: Ask| button(env.t(label)).on(Act::Paste(id.clone(), ask));
    let rich = item.kind == Kind::Text && item.long;
    let mut actions: Vec<Node> = Vec::new();
    if popup {
        actions.push(paste("action.paste", Ask::default()).primary().into());
        actions.push(paste("action.pasteEnter", Ask { enter: true, ..Ask::default() }).into());
        if rich {
            actions.push(paste("action.pastePlain", Ask { plain: true, ..Ask::default() }).into());
        }
    }
    let copy = button(env.t("action.copy")).on(Act::Copy(id.clone()));
    actions.push(if popup { copy.into() } else { copy.primary().into() });
    if rich {
        actions.push(button(env.t("action.copyPlain")).on(Act::CopyPlain(id.clone())).into());
    }
    if item.kind != Kind::Text {
        actions.push(button(env.t("action.copyPath")).on(Act::CopyPath(id.clone())).into());
    }
    if reading::words(item).is_some() {
        actions.push(button(env.t("action.copyWords")).on(Act::CopyWords(id.clone())).into());
    }
    if item.kind == Kind::Text && !item.masked {
        actions.push(button(env.t("action.edit")).on(Act::Edit(id.clone())).into());
    }
    actions
}

fn editor(editing: &Editing, env: &Env) -> Node {
    let words = textarea(EDIT_INPUT, env.t("detail.edit"))
        .value(editing.from.as_str())
        .lines(4, 12)
        .autofocus()
        .on(Act::Draft)
        .submit(Act::SaveEdit);
    let buttons: [Node; 2] = [
        button(env.t("action.save")).primary().on(Act::SaveEdit).into(),
        button(env.t("action.cancel")).ghost().on(Act::CancelEdit).into(),
    ];
    column([Node::from(words), row(buttons).gap(Size::S).into()]).gap(Size::S).into()
}

fn contents(item: &Item, limit: usize, env: &Env) -> Vec<Node> {
    let mut blocks: Vec<Node> = Vec::new();
    match item.kind {
        Kind::Text if item.masked => {
            blocks.push(text(item.preview.as_str()).into());
            blocks.push(text(env.t("detail.secret")).tone(Tone::Dim).into());
        }
        Kind::Text => {
            let whole = item.text.as_deref().unwrap_or_default();
            let shown = head(whole, limit);
            let mut words = text(shown);
            words.selectable = true;
            blocks.push(words.into());
            if shown.len() < whole.len() {
                blocks.push(text(env.t("detail.more")).tone(Tone::Dim).into());
            }
            if item.truncated {
                blocks.push(text(env.t("detail.truncated")).tone(Tone::Warn).into());
            }
        }
        Kind::Image => {
            let words = title(item, env);
            if let Some(shown) = picture(item, &words) {
                blocks.push(shown.contain().tallest(PICTURE_TALLEST).into());
            }
            blocks.push(text(words).into());
        }
        Kind::Files => {
            if let Some(shown) = picture(item, &title(item, env)) {
                blocks.push(shown.contain().tallest(PICTURE_TALLEST).into());
            }
            let paths = item.files.clone().unwrap_or_default();
            let rows = paths.iter().map(|path| row_item(path.as_str(), path.as_str()));
            blocks.push(List::of("files", rows).name(env.t("detail.files")).into());
        }
        _ => {},
    }
    if item.kind != Kind::Text && item.masked {
        blocks.push(text(env.t("detail.secretPicture")).tone(Tone::Dim).into());
    }
    if let Some(read) = reading::words(item) {
        blocks.push(text(env.t("detail.words")).tone(Tone::Dim).into());
        let mut words = text(head(read, limit));
        words.selectable = true;
        blocks.push(words.into());
    }
    blocks
}

pub fn peek(item: &Item, env: &Env) -> Node {
    column(contents(item, PEEK_BYTES, env)).gap(Size::S).into()
}

pub fn detail(item: &Item, screen: &Screen, popup: bool, env: &Env) -> Node {
    let id = item.id.clone();
    let mut blocks: Vec<Node> = vec![button(env.t("action.back")).icon("arrow-left").ghost().on(Act::Back).into()];
    if let Some(editing) = screen.editing.as_ref().filter(|editing| editing.id == id) {
        blocks.push(editor(editing, env));
        return column(blocks).gap(Size::S).into();
    }
    blocks.extend(contents(item, DETAIL_BYTES, env));
    if !item.masked {
        let mut written = item.note.clone();
        for tag in &item.tags {
            written.push_str(" #");
            written.push_str(tag);
        }
        let mut note = input(NOTE_INPUT, env.t("detail.note"))
            .placeholder(env.t("detail.notePlaceholder"))
            .value(written.trim())
            .submit(Act::Note(id.clone()));
        if screen.annotating {
            note = note.autofocus();
        }
        blocks.push(note.into());
    }
    let mut actions = ways(item, popup, env);
    let star = if item.favorite { "action.unfavorite" } else { "action.favorite" };
    actions.push(button(env.t(star)).on(Act::Favorite(id.clone())).into());
    actions.push(button(env.t("action.delete")).danger().disabled(item.favorite).on(Act::Remove(id)).into());
    blocks.push(row(actions).gap(Size::S).wrap().into());
    column(blocks).gap(Size::S).into()
}

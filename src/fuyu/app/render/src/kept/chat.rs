use std::rc::Rc;

use app_kit::chat::{Block, Chat, Turn};
use fuyu_view::{self as view, ChatBlock, DiffRow};
use gpui::{AppContext, Context, Entity, SharedString};

use crate::{at::At, draw::words, page::Page};

pub(super) struct ChatKept {
    pub entity: Entity<Chat>,
    full: view::Chat,
    missing: bool,
}

impl ChatKept {
    pub(super) fn snapshot(&self) -> Option<view::Chat> {
        if self.missing {
            return None;
        }
        let mut full = self.full.clone();
        full.append = None;
        Some(full)
    }
}

fn changes(diff: &view::Diff) -> String {
    if diff.rows.is_empty() {
        return format!("{}\n{}", diff.before, diff.after);
    }
    diff.rows.iter().map(|row| match row {
        DiffRow::Same { text, .. } => format!(" {text}"),
        DiffRow::Added { text, .. } => format!("+{text}"),
        DiffRow::Removed { text, .. } => format!("-{text}"),
        _ => "…".to_owned(),
    }).collect::<Vec<_>>().join("\n")
}

fn turn(made: &view::ChatTurn) -> Turn {
    let blocks = made.blocks.iter().enumerate().map(|(index, block)| {
        let id = SharedString::from(format!("{}:{index}", made.id));
        match block {
            ChatBlock::Text(s) => Block::Text(s.clone().into()),
            ChatBlock::Thinking(s) => Block::Thinking(s.clone().into()),
            ChatBlock::Error(s) => Block::Error(s.clone().into()),
            ChatBlock::Tool { name, output } => Block::Tool(name.clone().into(), output.clone().into()),
            ChatBlock::Code(code) => {
                let code = code.clone();
                Block::Content(code.source.clone().into(), Rc::new(move |_, _| words::code(&code, id.clone())))
            }
            ChatBlock::Diff(diff) => {
                let diff = diff.clone();
                Block::Content(changes(&diff).into(), Rc::new(move |_, _| words::diff(&diff, id.clone())))
            }
        }
    }).collect();
    Turn { id: made.id.clone().into(), author: made.author.clone().into(), mine: made.mine, blocks }
}

impl Page {
    pub(super) fn keep_chat(&mut self, made: &view::Chat, cx: &mut Context<Self>) {
        if let Some(kept) = self.kept.chats.get_mut(&made.id) {
            if let Some(part) = &made.append {
                if kept.missing || (part.seq <= kept.full.seq && kept.full.turns.last().is_some_and(|last| last.id == part.turn)) {
                    return;
                }
                if kept.full.apply(part) && let Some(last) = kept.full.turns.last() {
                    kept.entity.update(cx, |chat, cx| chat.replace_tail(turn(last), kept.full.writing, cx));
                } else {
                    kept.missing = true;
                    kept.entity.update(cx, Chat::missing);
                }
            } else if kept.missing || kept.full != *made {
                kept.full = made.clone();
                kept.missing = false;
                let turns = made.turns.iter().map(turn).collect();
                kept.entity.update(cx, |chat, cx| chat.respec(made.name.clone().into(), turns, made.writing, cx));
            }
            return;
        }
        let at = At::top(&self.shared);
        let turns = made.turns.iter().map(turn).collect();
        let entity = cx.new(|cx| Chat::new(made.name.clone(), turns, made.writing, cx).on_link(move |url, _, _| at.link(&url)));
        let missing = made.append.is_some();
        if missing {
            entity.update(cx, Chat::missing);
        }
        self.kept.chats.insert(made.id.clone(), ChatKept { entity, full: made.clone(), missing });
    }
}

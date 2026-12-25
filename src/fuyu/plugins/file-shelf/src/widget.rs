use fuyu_contracts_clipboard::shelf::State;
use fuyu_plugin::view::{Button, List, Node, Size, Tone, column, icon, row_item, text};
use fuyu_plugin::{Env, Row};

use crate::item::Item;
use crate::page::{notice, picture};
use crate::{Act, FileShelf};

pub const WIDGET: &str = "shelf";
pub const WIDGET_LIST: &str = "shelf-files";
pub const ALL: &str = "*";
pub const MORE: &str = "more";

const NARROW: u32 = 160;
const ROW_TALL: u32 = 32;
const THUMB: u32 = 20;

fn line(item: &Item, env: &Env) -> Row {
    let mut made = row_item(item.id.clone(), item.title()).lead(picture(item, THUMB)).on(Act::Page);
    if item.state != State::Present {
        made.title[0].tone = Tone::Dim;
        return made;
    }
    made.files([item.path.clone()]).button(Button::icon_only("external-link", env.t("action.open")).on(Act::Open))
}

fn stack(items: &[Item], env: &Env) -> Row {
    let there = items.iter().filter(|item| item.state == State::Present).map(|item| item.path.clone());
    let words = env.tf("widget.count", &[("n", &items.len())]);
    row_item(ALL, words).lead(icon("folder-input")).files(there).on(Act::Page)
}

pub fn fits(items: usize, tall: u32) -> usize {
    let room = usize::try_from(tall / ROW_TALL).unwrap_or(1).max(1);
    if items <= room { items } else { room - 1 }
}

pub fn widget(state: &FileShelf, wide: u32, tall: u32, env: &Env) -> Node {
    let shelf = state.shelf.lock();
    let mut blocks: Vec<Node> = state.screen.notice.iter().map(|one| notice(one, env)).collect();
    let rows: Vec<Row> = if shelf.items.is_empty() {
        Vec::new()
    } else if wide < NARROW {
        vec![stack(&shelf.items, env)]
    } else {
        let tall = tall.saturating_sub(if blocks.is_empty() { 0 } else { ROW_TALL });
        let fit = fits(shelf.items.len(), tall);
        let more = shelf.items.len() - fit;
        let last = (more > 0).then(|| {
            let words = env.tf(if fit == 0 { "widget.count" } else { "widget.more" }, &[("n", &more)]);
            row_item(MORE, words).lead(icon("ellipsis")).on(Act::Page)
        });
        shelf.items.iter().take(fit).map(|item| line(item, env)).chain(last).collect()
    };
    let nothing = text(env.t("widget.empty")).dim().size(Size::S).lines(3);
    let table = List::of(WIDGET_LIST, rows).name(env.t("page.list")).takes(Act::Dropped).on_dragged(Act::Dragged).empty(nothing);
    blocks.push(table.into());
    column(blocks).gap(Size::Xs).into()
}

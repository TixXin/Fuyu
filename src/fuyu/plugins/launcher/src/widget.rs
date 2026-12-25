use fuyu_plugin::view::{Align, Button, IconSource, Size, button, column, row, text};
use fuyu_plugin::{Env, Node};

use crate::page::{item_name, said};
use crate::quick::Item;
use crate::{Act, Launcher};

const STEPS: [(Size, u32); 3] = [(Size::Xl, 36), (Size::L, 32), (Size::M, 28)];
const GAP: u32 = 4;

pub fn fit(count: usize, width: u32, height: u32) -> (Size, usize) {
    let mut fits = (Size::M, 1);
    for (size, side) in STEPS {
        let along = |room: u32| ((room + GAP) / (side + GAP)).max(1) as usize;
        fits = (size, along(width) * along(height));
        if fits.1 >= count {
            break;
        }
    }
    fits
}

fn face(state: &Launcher, item: &Item, name: &str) -> IconSource {
    match item {
        Item::Builtin { builtin } => IconSource::Name(builtin.icon().to_owned()),
        Item::App { path, .. } => match state.icons.of(path) {
            Some(blob) => IconSource::Asset(format!("blob:{blob}")),
            None => IconSource::Emoji(name.chars().take(1).flat_map(char::to_uppercase).collect()),
        },
    }
}

fn sized(button: Button, size: Size) -> Button {
    Button { size, ..button }
}

fn tile(state: &Launcher, item: &Item, size: Size, env: &Env) -> Node {
    let name = item_name(state, item, env);
    let face = face(state, item, &name);
    sized(Button::icon_only("", name).icon_of(face), size).on(Act::Tile(item.key())).into()
}

pub fn widget(state: &Launcher, env: &Env) -> Node {
    if let Some(notice) = &state.screen.notice {
        let words = text(said(notice, env)).size(Size::S).lines(3);
        let read = sized(button(env.t("notice.read")), Size::S).on(Act::Read);
        return column([Node::from(words), row([read]).into()]).gap(Size::S).grow().into();
    }
    let items = state.items();
    if items.is_empty() {
        let add = sized(button(env.t("quick.add")), Size::S).on(Act::Manage);
        return column([Node::from(text(env.t("quick.none")).dim().size(Size::S).lines(2)), row([add]).into()]).gap(Size::S).grow().into();
    }
    let frame = env.frame();
    let (size, room) = fit(items.len(), frame.width, frame.height);
    let tiles = items.iter().take(room).map(|item| tile(state, item, size, env));
    row(tiles).wrap().gap(Size::Xs).align(Align::Start).into()
}

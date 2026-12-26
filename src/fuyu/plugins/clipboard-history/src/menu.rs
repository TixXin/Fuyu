use fuyu_contracts_clipboard::Kind;
use fuyu_plugin::Env;
use fuyu_plugin::view::{Menu, MenuItem, menu, menu_item};

use crate::Act;
use crate::item::Item;
use crate::paste::Ask;
use crate::reading::words;

pub fn row(item: &Item, popup: bool, env: &Env) -> Menu {
    let id = item.id.clone();
    let entry = |key: &str, act: Act| menu_item(key, env.t(&format!("action.{key}"))).on(act);
    let rich = item.kind == Kind::Text && item.long;
    let mut ways: Vec<MenuItem> = Vec::new();
    if popup {
        ways.push(entry("paste", Act::Paste(id.clone(), Ask::default())));
        ways.push(entry("pasteEnter", Act::Paste(id.clone(), Ask { enter: true, ..Ask::default() })));
        if rich {
            ways.push(entry("pastePlain", Act::Paste(id.clone(), Ask { plain: true, ..Ask::default() })));
        }
    }
    ways.push(entry("copy", Act::Copy(id.clone())));
    if rich {
        ways.push(entry("copyPlain", Act::CopyPlain(id.clone())));
    }
    if item.kind != Kind::Text {
        ways.push(entry("copyPath", Act::CopyPath(id.clone())));
    }
    if words(item).is_some() {
        ways.push(entry("copyWords", Act::CopyWords(id.clone())));
    }
    let star = if item.favorite { "unfavorite" } else { "favorite" };
    let mut own = vec![entry(star, Act::Favorite(id.clone())).shortcut("Ctrl+S")];
    if item.kind == Kind::Text && !item.masked {
        own.push(entry("edit", Act::Edit(id.clone())).shortcut("Ctrl+E"));
    }
    if !item.masked {
        own.push(entry("annotate", Act::Annotate(id.clone())).shortcut("Ctrl+M"));
    }
    own.push(entry("details", Act::Show(id.clone())));
    let delete = entry("delete", Act::Remove(id)).shortcut("Delete").danger().disabled(item.favorite);
    menu("", ways).group("", own).group("", [delete])
}

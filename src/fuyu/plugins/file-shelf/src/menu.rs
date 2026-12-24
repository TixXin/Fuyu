use fuyu_plugin::Env;
use fuyu_plugin::view::{Menu, MenuItem, menu, menu_item};

use fuyu_contracts_clipboard::shelf::State;

use crate::Act;
use crate::item::{Item, Target};

pub fn row(item: &Item, renames: bool, busy: bool, env: &Env) -> Menu {
    let there = item.state == State::Present;
    let entry = |key: &str, act: Act| menu_item(key, env.t(&format!("action.{key}"))).on(act);
    let mut make: Vec<MenuItem> = Vec::new();
    let targets: Vec<MenuItem> = Target::ALL
        .into_iter()
        .filter(|target| target.takes(item))
        .map(|target| {
            let words = env.tf("action.convertTo", &[("format", &target.label())]);
            menu_item(target.extension(), words).on(Act::Convert(target)).disabled(busy || !there)
        })
        .collect();
    make.extend(targets);
    make.push(entry("pack", Act::Pack).icon("archive").disabled(busy || !there));
    let mut own = vec![if item.pinned {
        entry("unpin", Act::Pin(false)).icon("pin-off")
    } else {
        entry("pin", Act::Pin(true)).icon("pin")
    }];
    if renames {
        own.push(menu_item("rename", env.t("action.rename")).icon("pencil").renames());
    }
    menu(
        "",
        [
            entry("open", Act::Open).icon("external-link").disabled(!there),
            entry("folder", Act::Folder).icon("folder-open"),
            entry("copy", Act::Copy).icon("copy").disabled(!there),
            entry("copyPath", Act::CopyPath).icon("link"),
        ],
    )
    .group("", make)
    .group("", own)
    .group("", [entry("remove", Act::Remove).icon("x")])
}

mod card;
mod cards;
mod commands;
mod icon;
mod menu;
mod place;
mod settings;
mod walk;

use crate::tray::Command;

fn command(plugin: &str, id: &str, name: &str) -> Command {
    Command {
        plugin: plugin.to_owned(),
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

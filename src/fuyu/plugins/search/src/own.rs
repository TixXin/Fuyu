use std::sync::Arc;

use fuyu_contracts_plugins::commands::{Command, Run};
use fuyu_contracts_search::source::{Item, Items, Source, Who};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Env, Failure};
use fuyu_system_desktop::apps::{Installed, Launch};

use crate::PLUGIN_ID;
use crate::mine::Place;
use crate::services::{Apps, Commands};

pub const COMMANDS: &str = "commands";
pub const APPS: &str = "apps";
pub const CHOSEN_APPS: (&str, &str) = ("@fuyu/launcher", "apps");

pub fn source(id: &str, title: &str) -> Source {
    let (icon, order) = if id == APPS { ("app-window", 10) } else { ("zap", 40) };
    Source { id: id.to_owned(), title: title.to_owned(), icon: icon.to_owned(), order, ..Source::default() }
}

fn command(command: Command, env: &Env) -> Item {
    let subtitle = match &command.key {
        Some(key) => format!("{} · {}", command.plugin_title, env.shortcut(key)),
        None => command.plugin_title.clone(),
    };
    let mut words = vec![command.plugin_title];
    words.extend(command.words);
    words.truncate(15);
    words.push(command.id.clone());
    Item {
        id: format!("{}#{}", command.plugin, command.id),
        title: if command.title.is_empty() { command.id } else { command.title },
        subtitle,
        words,
        ..Item::default()
    }
}

pub fn commands(list: Vec<Command>, env: &Env) -> Items {
    let shown = list.into_iter().filter(|command| command.plugin != PLUGIN_ID && !command.takes_selection);
    Items { source: COMMANDS.to_owned(), items: shown.map(|one| command(one, env)).collect(), ..Items::default() }
}

fn app(app: Installed) -> Item {
    Item {
        same_as: app.path.to_lowercase(),
        id: app.path,
        title: app.name,
        subtitle: app.folder,
        words: app.aliases,
        ..Item::default()
    }
}

pub fn apps(list: Vec<Installed>) -> Items {
    Items { source: APPS.to_owned(), items: list.into_iter().map(app).collect(), ..Items::default() }
}

#[derive(Clone)]
pub struct Runners {
    pub commands: Arc<dyn Commands>,
    pub apps: Arc<dyn Apps>,
}

pub fn is_own(who: &Who) -> bool {
    who.plugin == PLUGIN_ID
}

pub fn is_apps(who: &Who) -> bool {
    is_own(who) && who.source == APPS
}

pub fn path_of(place: &Place) -> Option<&str> {
    is_apps(&place.who).then_some(place.id.as_str())
}

pub async fn run(runners: &Runners, place: &Place) -> Result<bool, Failure> {
    if place.who.source == APPS {
        runners.apps.launch(Caller::default(), Launch { path: place.id.clone() }).await?;
        return Ok(false);
    }
    let missing = || Failure::new(Failure::NOT_FOUND, "no such command");
    let (plugin, id) = place.id.split_once('#').ok_or_else(missing)?;
    let known = runners.commands.list(Caller::default(), ()).await?;
    let known = known.into_iter().find(|command| command.plugin == plugin && command.id == id).ok_or_else(missing)?;
    runners.commands.run(Caller::default(), Run { plugin: known.plugin, id: known.id }).await?;
    Ok(known.opens_island)
}

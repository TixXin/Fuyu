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
    Source::new(id.to_owned(), title.to_owned()).with_icon(icon.to_owned()).with_order(order)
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
    Item::new(format!("{}#{}", command.plugin, command.id), if command.title.is_empty() { command.id } else { command.title })
        .with_subtitle(subtitle)
        .with_words(words)
}

pub fn commands(list: Vec<Command>, env: &Env) -> Items {
    let shown = list.into_iter().filter(|command| command.plugin != PLUGIN_ID && !command.takes_selection);
    Items::new(COMMANDS.to_owned(), shown.map(|one| command(one, env)).collect())
}

fn app(app: Installed) -> Item {
    let same_as = app.path.to_lowercase();
    Item::new(app.path, app.name)
        .with_same_as(same_as)
        .with_subtitle(app.folder)
        .with_words(app.aliases)
}

pub fn apps(list: Vec<Installed>) -> Items {
    Items::new(APPS.to_owned(), list.into_iter().map(app).collect())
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
        runners.apps.launch(Caller::default(), Launch::new(place.id.clone())).await?;
        return Ok(false);
    }
    let missing = || Failure::new(Failure::NOT_FOUND, "no such command");
    let (plugin, id) = place.id.split_once('#').ok_or_else(missing)?;
    let known = runners.commands.list(Caller::default(), ()).await?;
    let known = known.into_iter().find(|command| command.plugin == plugin && command.id == id).ok_or_else(missing)?;
    runners.commands.run(Caller::default(), Run::new(known.plugin, known.id)).await?;
    Ok(known.opens_island)
}

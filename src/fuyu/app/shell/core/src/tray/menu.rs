use super::{
    card::{Asker, Deed, IslandNow, island_step},
    commands::Command,
};

const COMMAND: &str = "command";
const SEPARATOR: char = '\n';

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuRow {
    Command(Command),
    Line,
    Island { shown: bool },
    Settings,
    Restart,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuPick {
    Command { plugin: String, id: String },
    Island,
    Settings,
    Restart,
    Quit,
}

const FIXED: [(MenuPick, &str); 4] = [
    (MenuPick::Island, "island"),
    (MenuPick::Settings, "settings"),
    (MenuPick::Restart, "restart"),
    (MenuPick::Quit, "quit"),
];

pub fn menu_rows(commands: &[Command], island: IslandNow) -> Vec<MenuRow> {
    let mut rows: Vec<MenuRow> = super::commands::listed(commands.iter().cloned())
        .into_iter()
        .map(MenuRow::Command)
        .collect();
    if !rows.is_empty() {
        rows.push(MenuRow::Line);
    }
    rows.extend([
        MenuRow::Island {
            shown: island.is_shown(),
        },
        MenuRow::Settings,
        MenuRow::Restart,
        MenuRow::Quit,
    ]);
    rows
}

impl MenuRow {
    pub fn pick(&self) -> Option<MenuPick> {
        Some(match self {
            Self::Line => return None,
            Self::Command(command) => MenuPick::Command {
                plugin: command.plugin.clone(),
                id: command.id.clone(),
            },
            Self::Island { .. } => MenuPick::Island,
            Self::Settings => MenuPick::Settings,
            Self::Restart => MenuPick::Restart,
            Self::Quit => MenuPick::Quit,
        })
    }
}

impl MenuPick {
    pub fn deed(self, island: IslandNow) -> Deed {
        match self {
            Self::Command { plugin, id } => Deed::Command { plugin, id },
            Self::Island => Deed::Island(island_step(island, Asker::Menu)),
            Self::Settings => Deed::Settings,
            Self::Restart => Deed::Restart,
            Self::Quit => Deed::Quit,
        }
    }

    pub fn name(&self) -> String {
        if let Self::Command { plugin, id } = self {
            return [COMMAND, plugin, id].join(&SEPARATOR.to_string());
        }
        let fixed = FIXED.iter().find(|(pick, _)| pick == self);
        fixed.map_or_else(String::new, |(_, name)| (*name).to_owned())
    }

    pub fn read(name: &str) -> Option<Self> {
        let Some(rest) = name.strip_prefix(COMMAND) else {
            let fixed = FIXED.iter().find(|(_, known)| *known == name);
            return fixed.map(|(pick, _)| pick.clone());
        };
        let (plugin, id) = rest.strip_prefix(SEPARATOR)?.split_once(SEPARATOR)?;
        (!plugin.is_empty() && !id.is_empty()).then(|| Self::Command {
            plugin: plugin.to_owned(),
            id: id.to_owned(),
        })
    }
}

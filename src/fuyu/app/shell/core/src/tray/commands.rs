pub const MAX_COMMANDS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub plugin: String,
    pub id: String,
    pub name: String,
}

pub fn listed(commands: impl IntoIterator<Item = Command>) -> Vec<Command> {
    let mut kept: Vec<Command> = Vec::new();
    for command in commands {
        if kept.len() == MAX_COMMANDS {
            break;
        }
        let nameless = [&command.plugin, &command.id, &command.name]
            .into_iter()
            .any(|word| word.trim().is_empty());
        let again = kept
            .iter()
            .any(|seen| (&seen.plugin, &seen.id) == (&command.plugin, &command.id));
        if !nameless && !again {
            kept.push(command);
        }
    }
    kept
}

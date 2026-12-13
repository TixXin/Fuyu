use serde_json::Value;

use crate::commands::CommandTable;

use super::{read_levels_snapshot, readers::list_outputs_now};

pub fn register(table: &mut CommandTable) -> Result<(), String> {
    table.register_typed("get_system_levels", |_: Value, _| Ok(read_levels_snapshot()))?;
    table.register_typed("get_audio_outputs", |_: Value, _| Ok(list_outputs_now()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_commands_are_registered_once() {
        let mut table = CommandTable::new();
        register(&mut table).unwrap();
        assert!(table.has("get_system_levels") && table.has("get_audio_outputs"));
        assert!(register(&mut table).is_err());
    }
}

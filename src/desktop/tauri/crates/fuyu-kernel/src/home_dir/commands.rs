use std::path::PathBuf;

use serde::Deserialize;

use crate::commands::CommandTable;

use super::data_home;

#[derive(Deserialize)]
struct EmptyParams {}

pub fn register(table: &mut CommandTable, home: PathBuf) -> Result<(), String> {
    table.register_typed("get_data_home", move |_: EmptyParams, _| Ok(data_home::describe(&home)))?;
    Ok(())
}

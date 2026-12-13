use std::{path::PathBuf, sync::Arc};

use serde::Deserialize;

use crate::commands::{CommandError, CommandTable};
use crate::runtime::KernelHooks;

use super::{find_lyrics, LyricsQuery};

#[derive(Deserialize)]
struct GetLyricsParams {
    query: LyricsQuery,
}

pub fn register(table: &mut CommandTable, home: PathBuf, hooks: Arc<dyn KernelHooks>) -> Result<(), String> {
    table.register_typed("get_lyrics", move |params: GetLyricsParams, _| {
        let hooks = Arc::clone(&hooks);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| CommandError::failed(format!("could not start the lyrics runtime: {error}")))?;
        runtime
            .block_on(find_lyrics(params.query, Ok(home.clone()), move || hooks.read_apple_music_token()))
            .map_err(CommandError::failed)
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::register;
    use crate::{commands::CommandTable, runtime::DefaultHooks};

    #[test]
    fn a_blank_title_answers_nothing_without_touching_the_network() {
        let mut table = CommandTable::new();
        register(&mut table, std::env::temp_dir(), Arc::new(DefaultHooks)).unwrap();
        let answer = table.call("get_lyrics", json!({ "query": { "title": "  " } })).unwrap();
        assert_eq!(answer, json!(null));
    }
}

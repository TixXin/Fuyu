use std::{path::PathBuf, sync::Arc};

use serde::Deserialize;

use crate::commands::{CommandError, CommandTable};

use super::{
    deletion::checked,
    history::HistoryCore,
    link_store::LinkStore,
    links::ClipboardLinkSettings,
};

pub const COMMAND_NAMES: [&str; 24] = [
    "get_clipboard_history",
    "toggle_clipboard_history_favorite",
    "set_clipboard_history_item_note",
    "delete_clipboard_history_item",
    "restore_clipboard_history_item",
    "delete_clipboard_history_items",
    "restore_clipboard_history_items",
    "edit_clipboard_history_text",
    "undo_clipboard_history_edit",
    "set_clipboard_pin_key",
    "set_clipboard_pin_order",
    "save_clipboard_snippet",
    "delete_clipboard_snippet",
    "clear_clipboard_history",
    "dismiss_clipboard_storage_notice",
    "export_clipboard_history",
    "import_clipboard_history",
    "get_clipboard_links",
    "add_clipboard_link",
    "remove_clipboard_link",
    "move_clipboard_link",
    "set_clipboard_link_settings",
    "export_clipboard_links",
    "import_clipboard_links",
];

pub type DownloadsDir = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

#[derive(Deserialize)]
struct NoParams {}

#[derive(Deserialize)]
struct IdParams {
    id: String,
}

#[derive(Deserialize)]
struct IdsParams {
    ids: Vec<String>,
}

#[derive(Deserialize)]
struct NoteParams {
    id: String,
    note: String,
}

#[derive(Deserialize)]
struct TextParams {
    id: String,
    text: String,
}

#[derive(Deserialize)]
struct PinKeyParams {
    id: String,
    key: Option<String>,
}

#[derive(Deserialize)]
struct SnippetParams {
    id: Option<String>,
    title: String,
    text: String,
}

#[derive(Deserialize)]
struct ContentParams {
    content: String,
}

#[derive(Deserialize)]
struct AddLinkParams {
    url: String,
    title: Option<String>,
}

#[derive(Deserialize)]
struct MoveLinkParams {
    id: String,
    to: usize,
}

#[derive(Deserialize)]
struct LinkSettingsParams {
    settings: ClipboardLinkSettings,
}

pub fn register(table: &mut CommandTable, history: Arc<HistoryCore>, links: Arc<LinkStore>, downloads: DownloadsDir) -> Result<(), String> {
    register_history(table, &history, &downloads)?;
    register_links(table, &links, &downloads)
}

fn register_history(table: &mut CommandTable, history: &Arc<HistoryCore>, downloads: &DownloadsDir) -> Result<(), String> {
    let core = Arc::clone(history);
    table.register_typed("get_clipboard_history", move |_: NoParams, _| core.snapshot().map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("toggle_clipboard_history_favorite", move |params: IdParams, _| core.toggle_favorite(&params.id).map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("set_clipboard_history_item_note", move |params: NoteParams, _| core.set_note(&params.id, &params.note).map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("delete_clipboard_history_item", move |params: IdParams, _| core.delete_items(&[params.id]).map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("restore_clipboard_history_item", move |params: IdParams, _| core.restore_items(&[params.id]).map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("delete_clipboard_history_items", move |params: IdsParams, _| {
        checked(params.ids).and_then(|ids| core.delete_items(&ids)).map_err(CommandError::failed)
    })?;
    let core = Arc::clone(history);
    table.register_typed("restore_clipboard_history_items", move |params: IdsParams, _| {
        checked(params.ids).and_then(|ids| core.restore_items(&ids)).map_err(CommandError::failed)
    })?;
    let core = Arc::clone(history);
    table.register_typed("edit_clipboard_history_text", move |params: TextParams, _| core.edit_text(&params.id, &params.text).map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("undo_clipboard_history_edit", move |params: IdParams, _| core.undo_edit(&params.id).map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("set_clipboard_pin_key", move |params: PinKeyParams, _| core.set_pin_key(&params.id, params.key).map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("set_clipboard_pin_order", move |params: IdsParams, _| core.set_pin_order(&params.ids).map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("save_clipboard_snippet", move |params: SnippetParams, _| {
        core.save_snippet(params.id.as_deref(), &params.title, &params.text).map_err(CommandError::failed)
    })?;
    let core = Arc::clone(history);
    table.register_typed("delete_clipboard_snippet", move |params: IdParams, _| core.delete_snippet(&params.id).map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("clear_clipboard_history", move |_: NoParams, _| core.clear().map_err(CommandError::failed))?;
    let core = Arc::clone(history);
    table.register_typed("dismiss_clipboard_storage_notice", move |_: NoParams, _| core.dismiss_storage_notice().map_err(CommandError::failed))?;
    let (core, downloads) = (Arc::clone(history), Arc::clone(downloads));
    table.register_typed("export_clipboard_history", move |_: NoParams, _| core.export(downloads()).map_err(CommandError::from))?;
    let core = Arc::clone(history);
    table.register_typed("import_clipboard_history", move |params: ContentParams, _| core.import(&params.content).map_err(CommandError::from))?;
    Ok(())
}

fn register_links(table: &mut CommandTable, links: &Arc<LinkStore>, downloads: &DownloadsDir) -> Result<(), String> {
    let store = Arc::clone(links);
    table.register_typed("get_clipboard_links", move |_: NoParams, _| store.get().map_err(CommandError::from))?;
    let store = Arc::clone(links);
    table.register_typed("add_clipboard_link", move |params: AddLinkParams, _| store.add(params.url, params.title).map_err(CommandError::from))?;
    let store = Arc::clone(links);
    table.register_typed("remove_clipboard_link", move |params: IdParams, _| store.remove(&params.id).map_err(CommandError::from))?;
    let store = Arc::clone(links);
    table.register_typed("move_clipboard_link", move |params: MoveLinkParams, _| store.move_to(&params.id, params.to).map_err(CommandError::from))?;
    let store = Arc::clone(links);
    table.register_typed("set_clipboard_link_settings", move |params: LinkSettingsParams, _| store.set_settings(params.settings).map_err(CommandError::from))?;
    let (store, downloads) = (Arc::clone(links), Arc::clone(downloads));
    table.register_typed("export_clipboard_links", move |_: NoParams, _| store.export(downloads()).map_err(CommandError::from))?;
    let store = Arc::clone(links);
    table.register_typed("import_clipboard_links", move |params: ContentParams, _| store.import(&params.content).map_err(CommandError::from))?;
    Ok(())
}

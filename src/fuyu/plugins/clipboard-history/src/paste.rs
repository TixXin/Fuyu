use std::sync::Arc;

use fuyu_contracts_clipboard::Kind;
use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_input::paste::{Paste, Pasted, Pasting};
use serde::{Deserialize, Serialize};

use crate::book::{Shared, lock};
use crate::serve::{Form, Services, copy_out};

const TERMINALS: &[&str] = &[
    "windowsterminal.exe",
    "openconsole.exe",
    "conhost.exe",
    "wezterm-gui.exe",
    "alacritty.exe",
    "mintty.exe",
    "tabby.exe",
    "hyper.exe",
    "warp.exe",
    "kitty.exe",
    "ghostty.exe",
    "terminal.app",
    "iterm.app",
    "warp.app",
    "ghostty.app",
    "kitty.app",
    "alacritty.app",
    "wezterm.app",
    "tabby.app",
    "hyper.app",
];

pub fn is_terminal(file: &str) -> bool {
    TERMINALS.contains(&file.to_lowercase().as_str())
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Ask {
    pub plain: bool,
    pub enter: bool,
}

#[derive(Debug)]
pub struct Put {
    pub id: String,
    pub pasted: Option<Result<Pasted, Failure>>,
    pub enter: bool,
    pub close: bool,
}

pub async fn put(
    book: Shared,
    services: Services,
    paste: Arc<dyn Pasting>,
    id: String,
    ask: Ask,
    now: i64,
) -> Result<Put, Failure> {
    let asks = {
        let rules = &lock(&book).rules;
        rules.auto_paste && (rules.terminal_image_path || rules.flatten_commands)
    };
    let into_terminal = asks
        && paste.target(Caller::default(), ()).await.ok().flatten().is_some_and(|app| is_terminal(&app.file));
    let (form, join, auto) = {
        let book = lock(&book);
        let rules = &book.rules;
        let is_text = book.find(&id).is_none_or(|item| item.kind == Kind::Text);
        let form = if into_terminal && rules.terminal_image_path && !is_text {
            Form::Path
        } else if ask.plain {
            Form::Plain
        } else {
            Form::Original
        };
        (form, into_terminal && rules.flatten_commands, rules.auto_paste)
    };
    copy_out(book, services, id.clone(), form, join, now).await?;
    let pasted = match auto {
        true => Some(paste.paste(Caller::default(), Paste::new().with_enter(ask.enter)).await),
        false => None,
    };
    Ok(Put { id, pasted, enter: ask.enter, close: false })
}

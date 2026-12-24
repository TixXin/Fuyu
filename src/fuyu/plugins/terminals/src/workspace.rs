use std::collections::BTreeMap;

use fuyu_contracts_agents::jump::Goto;
use fuyu_system_machine::process::Process;

use crate::missing::Reach;
use crate::orca::{self, Chat};
use crate::panes::output;
use crate::tabs::{self, ChatReach};

#[derive(Debug, Default)]
pub struct Target {
    pub handle: Option<String>,
    pub chat: Option<String>,
    pub bot: Option<String>,
    place: Option<Chat>,
}

impl Target {
    pub fn known(env: &BTreeMap<String, String>, goto: &Goto) -> Self {
        let value = |name: &str| env.get(name).map(String::as_str);
        Self {
            handle: value("ORCA_TERMINAL_HANDLE").filter(|one| orca::is_terminal_handle(one)).map(str::to_string),
            chat: value("ORCA_AGENT_SESSION_ID").filter(|one| orca::is_chat_id(one)).map(str::to_string),
            bot: (!goto.remote).then(|| orca::bot_of_folder(&goto.folder)).flatten(),
            place: None,
        }
    }

    pub fn is_none(&self) -> bool {
        self.handle.is_none() && self.chat.is_none() && self.bot.is_none() && self.place.is_none()
    }

    pub async fn find(&mut self, process: &dyn Process, cli: &str, goto: &Goto) {
        if matches!(goto.agent.as_str(), "claudeCode" | "codex")
            && let Some(list) = output(process, cli, &["terminal", "list", "--json"]).await
        {
            let name = if goto.agent == "codex" { "codex" } else { "claude" };
            self.handle = orca::terminal_titled(&list, name, &goto.title).or_else(|| {
                (goto.agent == "codex").then(|| orca::only_terminal_in(&list, name, &goto.folder)).flatten()
            });
        }
        if self.handle.is_none() {
            self.place = listed_chat(process, cli, goto).await;
        }
    }
}

async fn listed_chat(process: &dyn Process, cli: &str, goto: &Goto) -> Option<Chat> {
    let names = orca::agent_names(&goto.agent);
    if names.is_empty() {
        return None;
    }
    let list = output(process, cli, &["agent", "list", "--json"]).await?;
    orca::chat_in_list(&list, names, &goto.folder, &goto.title, &goto.reply)
}

async fn shown_chat(process: &dyn Process, cli: &str, id: &str) -> Option<Chat> {
    let selector = format!("orca_session_id:{id}");
    let shown = output(process, cli, &["agent", "show", &selector, "--json"]).await?;
    orca::chat_shown(&shown)
}

async fn activate(process: &dyn Process, cli: &str, worktree: &str) -> bool {
    if !orca::can_activate(worktree) {
        return false;
    }
    let selector = format!("id:{worktree}");
    let done = output(process, cli, &["worktree", "activate", "--worktree", &selector, "--json"]).await;
    done.and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok()).is_some_and(|value| value["ok"] == true)
}

pub async fn switch(
    process: &dyn Process,
    reach: &dyn Reach,
    cli: &str,
    window: u64,
    env: &BTreeMap<String, String>,
    goto: &Goto,
    target: &Target,
) -> bool {
    if let Some(handle) = &target.handle {
        return output(process, cli, &["terminal", "switch", "--terminal", handle]).await.is_some();
    }
    let chat = target.chat.as_deref().or_else(|| target.place.as_ref().map(|place| place.id.as_str()));
    if let (Some(bot), Some(chat)) = (target.bot.as_deref(), chat) {
        return output(process, cli, &["bot", "chats", "open", chat, "--bot", bot, "--focus"]).await.is_some();
    }
    if let Some(pane) = env.get("ORCA_PANE_KEY") {
        let list = output(process, cli, &["terminal", "list", "--json"]).await;
        if let Some(handle) = list.and_then(|list| orca::terminal_in_pane(&list, pane)) {
            return output(process, cli, &["terminal", "switch", "--terminal", &handle]).await.is_some();
        }
    }
    let place = match (&target.place, &target.chat) {
        (Some(place), _) => Some(place.clone()),
        (None, Some(id)) => match shown_chat(process, cli, id).await {
            Some(place) => Some(place),
            None => listed_chat(process, cli, goto).await,
        },
        (None, None) if target.bot.is_some() => listed_chat(process, cli, goto).await,
        (None, None) => None,
    };
    let Some(place) = place else { return false };
    if let Some(bot) = target.bot.as_deref() {
        return output(process, cli, &["bot", "chats", "open", &place.id, "--bot", bot, "--focus"]).await.is_some();
    }
    let workspace = activate(process, cli, &place.worktree);
    tabs::orca_chat(reach, window, &place, workspace).await == ChatReach::Chat
}

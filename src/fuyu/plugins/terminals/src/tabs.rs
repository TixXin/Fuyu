use fuyu_plugin::api::Caller;

use crate::matching::{only_tab_titled, tab_shows_title};
use crate::missing::{ConsoleTab, Element, Press, Reach, Role, Within};
use crate::orca::{self, Chat};

async fn elements(reach: &dyn Reach, window: u64) -> Vec<Element> {
    reach.elements(Caller::default(), Within { window }).await.unwrap_or_default()
}

async fn press(reach: &dyn Reach, window: u64, element: u64) -> bool {
    reach.press(Caller::default(), Press { window, element }).await.is_ok()
}

async fn titled_tab(reach: &dyn Reach, window: u64, title: &str) -> bool {
    let all = elements(reach, window).await;
    let tabs: Vec<&Element> = all.iter().filter(|one| one.role == Role::Tab).collect();
    match only_tab_titled(tabs.iter().map(|one| one.name.as_str()), title) {
        Some(at) => press(reach, window, tabs[at].id).await,
        None => false,
    }
}

pub async fn windows_terminal(
    reach: &dyn Reach,
    window: u64,
    siblings: &[u64],
    pids: &[u32],
    title: &str,
    console: bool,
) -> Option<u64> {
    if console {
        let asked = ConsoleTab { window, pids: pids.to_vec() };
        if reach.console_tab(Caller::default(), asked).await.unwrap_or(false) {
            return Some(window);
        }
        return titled_tab(reach, window, title).await.then_some(window);
    }
    for one in std::iter::once(window).chain(siblings.iter().copied()) {
        if titled_tab(reach, one, title).await {
            return Some(one);
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatReach {
    Chat,
    Workspace,
    Neither,
}

fn worktree<'a>(all: &'a [Element], chat: &Chat) -> Option<&'a Element> {
    all.iter().find(|one| orca::is_worktree_item(&one.dom_id, &chat.worktree))
}

async fn worktree_in_sidebar(reach: &dyn Reach, window: u64, chat: &Chat) -> bool {
    let mut all = elements(reach, window).await;
    if worktree(&all, chat).is_none() {
        let Some(repo) = chat.repo.as_deref() else { return false };
        let folded = all.iter().find(|one| {
            one.role == Role::Button
                && one.expanded == Some(false)
                && orca::is_project_item(&one.dom_id, &one.name, repo)
        });
        let Some(project) = folded.map(|one| one.id) else { return false };
        if !press(reach, window, project).await {
            return false;
        }
        all = elements(reach, window).await;
    }
    match worktree(&all, chat) {
        Some(item) if item.current => true,
        Some(item) => press(reach, window, item.id).await,
        None => false,
    }
}

async fn chat_tab(reach: &dyn Reach, window: u64, title: &str) -> bool {
    let all = elements(reach, window).await;
    let tabs: Vec<&Element> = all.iter().filter(|one| one.role == Role::Tab).collect();
    let exact = |tab: &&&Element| tab.texts.iter().any(|text| text.trim().eq_ignore_ascii_case(title.trim()));
    let loose = |tab: &&&Element| tab.texts.iter().any(|text| tab_shows_title(text, title));
    let found = tabs.iter().find(exact).or_else(|| tabs.iter().find(loose)).map(|tab| tab.id);
    match found {
        Some(id) => press(reach, window, id).await,
        None => false,
    }
}

async fn sidebar_toggle(reach: &dyn Reach, window: u64) -> bool {
    let all = elements(reach, window).await;
    let toggle = all.iter().find(|one| one.role == Role::Button && orca::is_sidebar_toggle(&one.name));
    match toggle.map(|one| one.id) {
        Some(id) => press(reach, window, id).await,
        None => false,
    }
}

pub async fn orca_chat(
    reach: &dyn Reach,
    window: u64,
    chat: &Chat,
    activate: impl Future<Output = bool>,
) -> ChatReach {
    let mut workspace = worktree_in_sidebar(reach, window, chat).await;
    if !workspace {
        if chat_tab(reach, window, &chat.title).await {
            return ChatReach::Chat;
        }
        workspace = activate.await;
    }
    if !workspace && sidebar_toggle(reach, window).await {
        workspace = worktree_in_sidebar(reach, window, chat).await;
    }
    if chat_tab(reach, window, &chat.title).await {
        ChatReach::Chat
    } else if workspace {
        ChatReach::Workspace
    } else {
        ChatReach::Neither
    }
}

pub fn conversation_url_matches(url: &str, session: &str) -> bool {
    if session.is_empty() || session.contains(['/', '?', '#']) {
        return false;
    }
    let bare = url.split(['#', '?']).next().unwrap_or(url);
    let path = match bare.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("", |at| &rest[at..]),
        None => bare,
    };
    match path.strip_prefix("/c/").and_then(|rest| rest.strip_prefix(session)) {
        Some(rest) => rest.is_empty() || rest.starts_with('/'),
        None => false,
    }
}

pub async fn antigravity_conversation(reach: &dyn Reach, window: u64, session: &str) -> bool {
    let all = elements(reach, window).await;
    if all.iter().any(|one| one.role == Role::Document && conversation_url_matches(&one.url, session)) {
        return true;
    }
    let link = all.iter().find(|one| one.role == Role::Link && conversation_url_matches(&one.url, session));
    match link.map(|one| one.id) {
        Some(id) => press(reach, window, id).await,
        None => false,
    }
}

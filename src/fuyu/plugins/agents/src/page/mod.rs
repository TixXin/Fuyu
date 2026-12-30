pub mod arrange;
mod detail;
mod reading;
mod view;

use std::sync::Arc;

use fuyu_contracts_agents::{
    Session,
    agents::Key,
    jump::{Landed, Reach, TerminalsV1},
};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_contracts_island::Open as OpenIsland;
use fuyu_plugin::view::{Banner, Level, Tone, icon};
use fuyu_plugin::{Cx, Env, Failure, Node, Row};
use fuyu_system_input::clipboard::{Content, Write as WriteClipboard};
use fuyu_system_integration::shell::Reveal;
use serde::{Deserialize, Serialize};

use crate::jump::{self, Said};
use crate::rules::{Rules, folder_name};
use crate::serve::Server;
use crate::{Act, Agents, book};

pub use crate::page::arrange::Store;
use crate::page::arrange::{FilterTab, GroupBy, Sort, ViewMode, arrange as arrange_list, next_waiting, prepare};
use crate::services::{ClipboardV1, IslandV1, ShellIntegrationV1};

pub const LIST: &str = "sessions";
pub const BAR: &str = "status";
pub const JUMP_BANNER: &str = "jump";
pub const NEXT_WAITING: &str = "next-waiting";
const PAGE: &str = "main";
const BANNER_TTL_MS: u64 = 4_000;
pub const SEARCH_INPUT: &str = "search";
const UNDO_MS: u64 = 5_000;
const UNDO_SECONDS: u32 = 5;

enum UndoKind {
    Archived { keys: Vec<Key>, title: String },
    MutedFolder { key: String, label: String },
}

struct UndoState {
    seq: u64,
    at_ms: u64,
    kind: UndoKind,
}

impl UndoState {
    fn toast_id(&self) -> String {
        format!("undo-{}", self.seq)
    }

    fn message(&self, env: &Env) -> String {
        match &self.kind {
            UndoKind::Archived { keys, title } if keys.len() <= 1 => env.tf("toast.archivedOne", &[("title", title)]),
            UndoKind::Archived { keys, .. } => env.tf("toast.archivedMany", &[("n", &keys.len())]),
            UndoKind::MutedFolder { label, .. } => env.tf("toast.mutedFolder", &[("folder", label)]),
        }
    }
}

#[derive(Default)]
pub struct Screen {
    pub server: Option<Arc<Server>>,
    open: Option<reading::Open>,
    joined: bool,
    archived: bool,
    visible: bool,
    boxes: u64,
    query: String,
    filter: FilterTab,
    selected: Option<String>,
    detail_open: bool,
    peek: Option<String>,
    problem: Option<(String, Tone)>,
    row_problem: Option<(Key, String, Tone)>,
    undo: Option<UndoState>,
    toast: Option<(u64, String)>,
    seq: u64,
    last_waiting: Option<String>,
    asked_by_command: Option<Key>,
    handed_back: Option<Key>,
}

#[derive(Serialize, Deserialize)]
pub enum PageAct {
    Search,
    SubmitSearch,
    ClearSearch,
    Filter,
    ShowAllFilter,
    Picked,
    Peek,
    SelectRow(Key),
    CloseDetail,
    ArchiveOne(Key),
    RevealOne(Key),
    CopyPathOne(Key),
    CopyIdOne(Key),
    MenuRead,
    MenuPin,
    MenuFocus,
    MenuReveal,
    MenuCopyPath,
    MenuCopyId,
    MenuSeen,
    MenuHideFolder,
    MenuArchive,
    SetView(ViewMode),
    SetSort(Sort),
    SetGroup(GroupBy),
    ToggleHideFinished,
    ClearMutedFolders,
    ResetArrange,
    Undo,
    UndoGone,
    ToastGone,
    DismissProblem,
}

pub enum BgAct {
    Copied(Result<(), Failure>),
    Revealed(Result<(), Failure>),
}

fn open_page(cx: &mut Cx<Act>) {
    let island = cx.service::<IslandV1>();
    cx.send(async move { island.open(Caller::default(), OpenIsland::new().with_page(PAGE.to_owned())).await });
}

fn show_banner(title: String, tone: Tone, cx: &mut Cx<Act>) {
    let banner = Banner::new()
        .with_title(title)
        .with_icon(Some(icon("bot").source))
        .with_tone(tone)
        .with_level(Level::Active)
        .with_ttl_ms(BANNER_TTL_MS);
    cx.banner(JUMP_BANNER, &banner);
}

fn target_keys(cx: &Cx<Act>) -> Vec<Key> {
    let ids = cx
        .value::<Vec<String>>()
        .filter(|list| !list.is_empty())
        .or_else(|| cx.row().map(|row| vec![row.to_owned()]))
        .unwrap_or_default();
    ids.into_iter().filter_map(|id| book::key_of(&id)).collect()
}

impl Agents {
    pub(crate) fn effective_rules(&self, env: &Env) -> Rules {
        self.page.rules_with(Rules::read(env))
    }

    pub(crate) fn view_page(&self, env: &Env) -> Node {
        match &self.screen.open {
            _ if self.screen.joined => self.joined_page(env),
            Some(open) => self.view_session(open, env),
            None => view::page(self, env),
        }
    }

    pub(crate) fn screen_joined(&mut self, on: bool) {
        self.screen.joined = on;
    }

    pub(crate) fn screen_problem(&mut self, words: String, tone: Tone) {
        self.screen.problem = Some((words, tone));
    }

    pub(crate) fn said_by_phone(&self, phone: &str, tool: &str, cx: &mut Cx<Act>) {
        show_banner(cx.tf("card.byPhone", &[("phone", &phone), ("tool", &tool)]), Tone::Accent, cx);
    }

    pub(crate) fn view_rows(&self, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        view::rows(self, list, from, to, env)
    }

    pub(crate) fn page_visible(&mut self, visible: bool, cx: &mut Cx<Act>) {
        self.screen.visible = visible;
        if visible {
            self.follow(cx);
            return;
        }
        self.screen.peek = None;
        self.screen.problem = None;
        self.screen.row_problem = None;
        self.screen.toast = None;
    }

    fn total_known_sessions(&self) -> usize {
        self.sent.as_ref().map_or(0, Vec::len)
    }

    fn muted_session_count(&self) -> usize {
        if self.page.muted_folders.is_empty() {
            return 0;
        }
        self.book.merged().into_iter().filter(|kept| self.page.mutes(&kept.session.folder)).count()
    }

    fn active_undo(&self, now_ms: u64) -> Option<&UndoState> {
        self.screen.undo.as_ref().filter(|undo| now_ms.saturating_sub(undo.at_ms) <= UNDO_MS)
    }

    fn row_problem(&self, key: &Key) -> Option<(&str, Tone)> {
        let found = self.screen.row_problem.as_ref().filter(|(known, _, _)| known == key);
        found.map(|(_, words, tone)| (words.as_str(), *tone))
    }

    pub(crate) fn session_of(&self, key: &Key) -> Option<&Session> {
        self.sent.as_deref()?.iter().find(|one| one.agent == key.agent && one.id == key.id)
    }

    pub(crate) fn jump_to(&mut self, key: Key, cx: &mut Cx<Act>) {
        let Some(goto) = self.session_of(&key).map(jump::goto) else {
            self.screen.problem = Some((cx.t("jump.gone").to_owned(), Tone::Warn));
            return;
        };
        self.screen.problem = None;
        self.screen.row_problem = None;
        self.book.see(&key);
        let terminals = cx.service::<TerminalsV1>();
        cx.run(async move { terminals.jump(Caller::default(), goto).await }, move |landed| Act::Jumped(key, landed));
        self.refresh(cx);
    }

    pub(crate) fn jump_after_handing_back(&mut self, key: Key, cx: &mut Cx<Act>) {
        self.screen.handed_back = Some(key.clone());
        self.jump_to(key, cx);
    }

    pub(crate) fn jumped(&mut self, key: Key, landed: Result<Landed, Failure>, cx: &mut Cx<Act>) {
        if self.screen.handed_back.take_if(|asked| *asked == key).is_some() && landed.is_err() {
            return;
        }
        let by_command = self.screen.asked_by_command.take_if(|asked| *asked == key).is_some();
        let nowhere = !matches!(&landed, Ok(landed) if landed.reach != Reach::Nowhere);
        let said = match landed {
            Ok(landed) => jump::said(&landed, cx),
            Err(_) => Said::Problem(cx.t("jump.noTerminals").to_owned()),
        };
        let (words, tone) = match said {
            Said::Nothing => (None, Tone::Plain),
            Said::Message(words) => (Some(words), Tone::Accent),
            Said::Problem(words) => (Some(words), Tone::Warn),
        };
        if tone == Tone::Warn {
            self.screen.problem = words.clone().map(|words| (words, tone));
        }
        self.note_on_session(&key, words.clone());
        if by_command {
            if let Some(words) = words.clone() {
                show_banner(words, tone, cx);
            }
            if nowhere {
                open_page(cx);
            }
        }
        self.screen.row_problem = words.map(|words| (key, words, tone));
    }

    pub(crate) fn run_command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command != NEXT_WAITING {
            return;
        }
        let entries = prepare(self.sent.as_deref().unwrap_or_default());
        let Some(next) = next_waiting(&entries, self.screen.last_waiting.as_deref()) else {
            self.screen.last_waiting = None;
            show_banner(cx.t("jump.noneWaiting").to_owned(), Tone::Plain, cx);
            return;
        };
        self.screen.last_waiting = Some(next.id);
        self.screen.asked_by_command = Some(next.key.clone());
        self.jump_to(next.key, cx);
    }

    pub(crate) fn place_bar(&self, cx: &mut Cx<Act>) {
        let entries = prepare(self.sent.as_deref().unwrap_or_default());
        match detail::trail(&entries, cx) {
            Some(trail) => cx.trail(BAR, &trail),
            None => cx.hide_trail(BAR),
        }
    }

    fn archive_keys(&mut self, keys: Vec<Key>, cx: &mut Cx<Act>) {
        let mut archived = Vec::new();
        let mut first_title = String::new();
        for key in keys {
            let Some(session) = self.session_of(&key) else { continue };
            if first_title.is_empty() {
                let raw = jump::shown_title(session).trim();
                first_title = if raw.is_empty() { jump::agent_name(session) } else { raw }.to_owned();
            }
            self.book.archive(&key);
            archived.push(key);
        }
        if archived.is_empty() {
            return;
        }
        let gone = |selected: &str| archived.iter().any(|key| format!("{}/{}", key.agent, key.id) == selected);
        if self.screen.selected.as_deref().is_some_and(gone) {
            self.screen.detail_open = false;
        }
        self.offer_undo(UndoKind::Archived { keys: archived, title: first_title }, cx);
    }

    fn offer_undo(&mut self, kind: UndoKind, cx: &mut Cx<Act>) {
        self.screen.seq += 1;
        self.screen.undo = Some(UndoState { seq: self.screen.seq, at_ms: cx.now_ms(), kind });
        self.screen.toast = None;
        self.refresh(cx);
    }

    fn reveal_key(&mut self, key: &Key, cx: &mut Cx<Act>) {
        let Some(session) = self.session_of(key) else { return };
        let path = session.folder.trim().to_owned();
        if path.is_empty() || session.remote {
            return;
        }
        let shell = cx.service::<ShellIntegrationV1>();
        cx.run(
            async move { shell.reveal(Caller::default(), Reveal::new(vec![path])).await },
            |result| Act::PageBg(BgAct::Revealed(result)),
        );
    }

    fn copy_text(&mut self, value: String, cx: &mut Cx<Act>) {
        if value.is_empty() {
            return;
        }
        let clipboard = cx.service::<ClipboardV1>();
        let write = WriteClipboard::new(Content::text(value)).with_unrecorded(false);
        cx.run(
            async move { clipboard.write(Caller::default(), write).await },
            |result| Act::PageBg(BgAct::Copied(result)),
        );
    }

    fn copy_folder(&mut self, key: &Key, cx: &mut Cx<Act>) {
        if let Some(folder) = self.session_of(key).map(|session| session.folder.clone()) {
            self.copy_text(folder, cx);
        }
    }

    fn hide_folder_of(&mut self, key: &Key, cx: &mut Cx<Act>) {
        let Some(folder) = self.session_of(key).map(|session| session.folder.trim().to_owned()) else { return };
        let Some(muted) = self.page.mute_folder(&folder) else { return };
        let short = folder_name(&folder);
        let label = if short.is_empty() { folder.clone() } else { short.to_owned() };
        self.offer_undo(UndoKind::MutedFolder { key: muted, label }, cx);
    }

    fn submit_search(&mut self, cx: &mut Cx<Act>) {
        if let Some(typed) = cx.value::<String>() {
            self.screen.query = typed;
        }
        let entries = prepare(self.sent.as_deref().unwrap_or_default());
        let arranged = arrange_list(&entries, &self.page, self.screen.filter, &self.screen.query, cx);
        let selected = self.screen.selected.as_deref();
        let chosen = selected
            .and_then(|id| arranged.rows.iter().find(|entry| entry.id == id))
            .or_else(|| arranged.rows.first())
            .map(|entry| entry.key.clone());
        if let Some(key) = chosen {
            self.jump_to(key, cx);
        }
    }

    fn undo(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let Some(undo) = self.screen.undo.take() else { return };
        if now.saturating_sub(undo.at_ms) > UNDO_MS {
            return;
        }
        match undo.kind {
            UndoKind::Archived { keys, .. } => keys.iter().for_each(|key| self.book.restore(key)),
            UndoKind::MutedFolder { key, .. } => self.page.unmute_folder(&key),
        }
        self.refresh(cx);
    }

    fn menu_act(&mut self, act: PageAct, cx: &mut Cx<Act>) {
        let keys = target_keys(cx);
        if matches!(act, PageAct::MenuArchive) {
            return self.archive_keys(keys, cx);
        }
        if matches!(act, PageAct::MenuSeen) {
            keys.iter().for_each(|key| self.book.see(key));
            return self.refresh(cx);
        }
        let Some(first) = keys.into_iter().next() else { return };
        match act {
            PageAct::MenuRead => self.show(first, cx),
            PageAct::MenuPin => {
                let pinned = self.session_of(&first).is_some_and(|session| session.pinned);
                self.book.pin(&first, !pinned);
                self.refresh(cx);
            }
            PageAct::MenuFocus => self.jump_to(first, cx),
            PageAct::MenuReveal => self.reveal_key(&first, cx),
            PageAct::MenuCopyPath => self.copy_folder(&first, cx),
            PageAct::MenuCopyId => self.copy_text(first.id, cx),
            PageAct::MenuHideFolder => self.hide_folder_of(&first, cx),
            _ => {}
        }
    }

    pub(crate) fn page_act(&mut self, act: PageAct, cx: &mut Cx<Act>) {
        match act {
            PageAct::Search => {
                self.screen.query = cx.value().unwrap_or_default();
                self.screen.detail_open = false;
            }
            PageAct::SubmitSearch => self.submit_search(cx),
            PageAct::ClearSearch => {
                self.screen.query.clear();
                if let Some(surface) = cx.surface().cloned() {
                    cx.edit(&surface, SEARCH_INPUT, Edit::Clear);
                }
            }
            PageAct::Filter => {
                let id: String = cx.value().unwrap_or_default();
                self.screen.filter = FilterTab::from_id(&id);
                self.screen.detail_open = false;
            }
            PageAct::ShowAllFilter => self.screen.filter = FilterTab::All,
            PageAct::Picked => {
                let picked: Vec<String> = cx.value().unwrap_or_default();
                self.screen.selected = picked.into_iter().next();
            }
            PageAct::Peek => {
                let on = cx.value::<bool>().unwrap_or(false);
                self.screen.peek = cx.row().filter(|_| on).map(str::to_owned);
            }
            PageAct::SelectRow(key) => {
                self.screen.selected = Some(format!("{}/{}", key.agent, key.id));
                self.screen.detail_open = true;
            }
            PageAct::CloseDetail => self.screen.detail_open = false,
            PageAct::ArchiveOne(key) => self.archive_keys(vec![key], cx),
            PageAct::RevealOne(key) => self.reveal_key(&key, cx),
            PageAct::CopyPathOne(key) => self.copy_folder(&key, cx),
            PageAct::CopyIdOne(key) => self.copy_text(key.id, cx),
            PageAct::MenuRead
            | PageAct::MenuPin
            | PageAct::MenuFocus
            | PageAct::MenuReveal
            | PageAct::MenuCopyPath
            | PageAct::MenuCopyId
            | PageAct::MenuSeen
            | PageAct::MenuHideFolder
            | PageAct::MenuArchive => self.menu_act(act, cx),
            PageAct::SetView(view) => {
                self.page.view = view;
                self.screen.detail_open = false;
                self.screen.peek = None;
            }
            PageAct::SetSort(sort) => self.page.sort = sort,
            PageAct::SetGroup(group) => self.page.group = group,
            PageAct::ToggleHideFinished => {
                self.page.hide_finished = cx.value::<bool>().unwrap_or(!self.page.hide_finished);
            }
            PageAct::ClearMutedFolders => {
                self.page.muted_folders.clear();
                self.refresh(cx);
            }
            PageAct::ResetArrange => {
                self.page.reset_arrange();
                self.screen.detail_open = false;
            }
            PageAct::Undo => self.undo(cx),
            PageAct::UndoGone => {
                let id = cx.value::<String>();
                let shown = self.screen.undo.as_ref().map(UndoState::toast_id);
                if id.is_none() || id == shown {
                    self.screen.undo = None;
                }
            }
            PageAct::ToastGone => {
                let id = cx.value::<String>();
                let shown = self.screen.toast.as_ref().map(|(seq, _)| format!("info-{seq}"));
                if id.is_none() || id == shown {
                    self.screen.toast = None;
                }
            }
            PageAct::DismissProblem => {
                self.screen.problem = None;
                self.screen.row_problem = None;
            }
        }
    }

    pub(crate) fn page_bg(&mut self, act: BgAct, cx: &mut Cx<Act>) {
        match act {
            BgAct::Copied(Ok(())) => {
                self.screen.seq += 1;
                self.screen.toast = Some((self.screen.seq, cx.t("toast.copied").to_owned()));
            }
            BgAct::Copied(Err(_)) => {
                self.screen.problem = Some((cx.t("problem.copyFailed").to_owned(), Tone::Warn));
            }
            BgAct::Revealed(Ok(())) => {}
            BgAct::Revealed(Err(_)) => {
                self.screen.problem = Some((cx.t("problem.revealFailed").to_owned(), Tone::Warn));
            }
        }
    }
}

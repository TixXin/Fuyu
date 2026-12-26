use fuyu_plugin::view::{
    Align, Banner, Button, EmptyKind, IconSource, Level, Menu, Node, ROWS_PER_ASK, Row, Size, Tab, Tone, Trail, badge,
    button, column, empty, icon, list, menu, menu_item, row, row_item, tabs, text,
};
use fuyu_plugin::{Cx, Env};

use crate::model::{
    BusyKind, ClipboardItem, ExternalDrive, Notice, OpError, PendingPrompt, PromptAnswer, StorageEntry, format_bytes,
};
use crate::prompts::PROMPT_DURATION_MS;
use crate::{Act, ExternalStorage};

pub const PAGE_ID: &str = "main";
pub const TRAIL_ID: &str = "drives";
pub const BANNER_ID: &str = "insert";
pub const LIST_ID: &str = "entries";

const NARROW_WIDTH: u32 = 420;

pub fn view(state: &ExternalStorage, env: &Env) -> Node {
    let narrow = env.frame().width < NARROW_WIDTH;
    let locked = state.is_locked();
    let mut blocks: Vec<Node> = Vec::new();
    blocks.push(header(state, env, narrow, locked));

    if let Some(prompt) = state.prompts.pending() {
        blocks.push(prompt_card(prompt, env));
    }

    if state.drives.is_empty() {
        if let Some(notice) = &state.notice {
            blocks.push(notice_node(notice, env));
        }
        blocks.push(empty_drives(state, env));
        return column(blocks).gap(Size::S).into();
    }

    if state.drives.len() > 1 {
        blocks.push(drive_tabs(state, env));
    }

    blocks.push(nav_bar(state, env, narrow, locked));

    if let Some(clip) = &state.clipboard {
        blocks.push(clipboard_bar(clip, env, locked));
    }

    if let Some(pending) = &state.pending_delete {
        blocks.push(confirm_delete_card(&pending.name, env, locked));
    }

    if let Some(busy) = &state.busy {
        blocks.push(busy_bar(busy.kind, &busy.name, env));
    }

    if let Some(notice) = &state.notice {
        blocks.push(notice_node(notice, env));
    }

    let total = u32::try_from(state.entries.len()).unwrap_or(u32::MAX);
    let table = list(LIST_ID, total)
        .name(env.t("page.list"))
        .renames(Act::Rename)
        .empty(empty(env.t("empty.folder")).icon("folder-open"));
    blocks.push(table.into());

    column(blocks).gap(Size::S).into()
}

pub fn rows(state: &ExternalStorage, env: &Env, from: u32, to: u32) -> Vec<Row> {
    let locked = state.is_locked();
    let cut_path = state.clipboard.as_ref().map(|clip| clip.path.as_str());
    let count = to.saturating_sub(from).min(ROWS_PER_ASK) as usize;
    state
        .entries
        .iter()
        .skip(from as usize)
        .take(count)
        .map(|entry| entry_row(entry, state.safe_for_drag, cut_path, locked, env))
        .collect()
}

pub fn build_trail(drives: &[ExternalDrive], cx: &Cx<Act>) -> Option<Trail> {
    if drives.is_empty() {
        return None;
    }
    let names: Vec<&str> = drives.iter().map(|drive| drive.name.as_str()).collect();
    let label = if drives.len() == 1 {
        drives[0].name.clone()
    } else {
        cx.tf("bar.many", &[("n", &drives.len())])
    };
    let joined = names.join(", ");
    let name = cx.tf("bar.list", &[("names", &joined)]);
    Some(Trail {
        icon: Some(IconSource::Name("hard-drive".to_owned())),
        text: label,
        name,
        level: Level::Ambient,
        ..Trail::default()
    })
}

pub fn build_banner(prompt: &PendingPrompt, cx: &Cx<Act>) -> Banner {
    let id = prompt.drive_id.clone();
    Banner {
        title: cx.tf("banner.title", &[("name", &prompt.name)]),
        body: cx.t("banner.body").to_owned(),
        icon: Some(IconSource::Name("hard-drive".to_owned())),
        level: Level::Active,
        buttons: vec![
            button(cx.t("action.yes")).primary().on(Act::PromptAnswer {
                drive_id: id.clone(),
                answer: PromptAnswer::Yes,
            }),
            button(cx.t("action.snooze")).on(Act::PromptAnswer {
                drive_id: id.clone(),
                answer: PromptAnswer::Snooze,
            }),
            button(cx.t("action.no")).ghost().on(Act::PromptAnswer {
                drive_id: id,
                answer: PromptAnswer::No,
            }),
        ],
        ttl_ms: PROMPT_DURATION_MS,
        ..Banner::default()
    }
}

fn header(state: &ExternalStorage, env: &Env, narrow: bool, locked: bool) -> Node {
    let left: Node = match state.active_drive() {
        Some(drive) => match (drive.free_bytes, drive.total_bytes) {
            (Some(free), Some(total)) => {
                let free_str = format_bytes(free);
                let total_str = format_bytes(total);
                text(env.tf("page.freeSpace", &[("free", &free_str), ("total", &total_str)]))
                    .tone(Tone::Dim)
                    .size(Size::S)
                    .into()
            }
            _ => text(drive.name.as_str()).bold().into(),
        },
        None => text(env.t("page.title")).bold().into(),
    };

    let mut actions: Vec<Node> = Vec::new();
    if let Some(drive) = state.active_drive() {
        let ejecting_this = state.ejecting_drive_id.as_deref() == Some(drive.id.as_str());
        let label = if ejecting_this { env.t("action.ejecting") } else { env.t("action.eject") };
        let eject_btn = if narrow && !ejecting_this {
            Button::icon_only("log-out", env.t("action.eject"))
                .disabled(locked)
                .on(Act::Eject(drive.id.clone()))
        } else {
            button(label)
                .icon("log-out")
                .busy(ejecting_this)
                .disabled(locked)
                .on(Act::Eject(drive.id.clone()))
        };
        actions.push(eject_btn.into());
    }
    actions.push(
        Button::icon_only("refresh-cw", env.t("action.refresh"))
            .busy(state.scanning)
            .disabled(locked)
            .on(Act::Refresh)
            .into(),
    );
    actions.push(
        Button::icon_only("settings", env.t("action.settings"))
            .on(Act::OpenSettings)
            .into(),
    );

    row([left, row(actions).gap(Size::Xs).wrap().into()])
        .align(Align::Between)
        .gap(Size::S)
        .wrap()
        .into()
}

fn prompt_card(prompt: &PendingPrompt, env: &Env) -> Node {
    let id = prompt.drive_id.clone();
    let message = text(env.tf("page.promptBanner", &[("name", &prompt.name)]));
    let actions = row([
        button(env.t("action.yes")).primary().on(Act::PromptAnswer {
            drive_id: id.clone(),
            answer: PromptAnswer::Yes,
        }),
        button(env.t("action.snooze")).on(Act::PromptAnswer {
            drive_id: id.clone(),
            answer: PromptAnswer::Snooze,
        }),
        button(env.t("action.no")).ghost().on(Act::PromptAnswer {
            drive_id: id,
            answer: PromptAnswer::No,
        }),
    ])
    .gap(Size::Xs)
    .wrap();
    column([Node::from(message), actions.into()]).gap(Size::Xs).card().into()
}

fn empty_drives(state: &ExternalStorage, env: &Env) -> Node {
    if !state.initialized && state.scanning {
        return empty(env.t("empty.loading")).kind(EmptyKind::Loading).into();
    }
    if !state.initialized && state.scan_failed {
        return empty(env.t("empty.failedTitle"))
            .hint(env.t("empty.failedHint"))
            .kind(EmptyKind::Failed)
            .action(button(env.t("action.refresh")).on(Act::Refresh))
            .into();
    }
    empty(env.t("empty.title"))
        .hint(env.t("empty.body"))
        .icon("hard-drive")
        .action(button(env.t("action.refresh")).on(Act::Refresh))
        .into()
}

fn drive_tabs(state: &ExternalStorage, env: &Env) -> Node {
    let items: Vec<Tab> = state
        .drives
        .iter()
        .map(|drive| Tab {
            id: drive.id.clone(),
            label: drive.name.clone(),
            ..Tab::default()
        })
        .collect();
    tabs(state.active_drive_id.clone(), items)
        .name(env.t("page.drives"))
        .on(Act::SelectDrive)
        .into()
}

fn nav_bar(state: &ExternalStorage, env: &Env, narrow: bool, locked: bool) -> Node {
    let up = Button::icon_only("arrow-up", env.t("action.goUp"))
        .disabled(!state.can_go_up || locked)
        .on(Act::GoUp);
    let mut parts: Vec<Node> = vec![up.into()];
    let crumbs = &state.breadcrumbs;
    let max_shown = if narrow { 2 } else { 4 };
    let start = crumbs.len().saturating_sub(max_shown);
    if start > 0 {
        parts.push(text("…").tone(Tone::Dim).size(Size::S).into());
    }
    for (offset, crumb) in crumbs[start..].iter().enumerate() {
        if offset > 0 || start > 0 {
            parts.push(text("/").tone(Tone::Dim).size(Size::S).into());
        }
        let last = start + offset + 1 == crumbs.len();
        if last {
            parts.push(text(crumb.name.as_str()).bold().size(Size::S).into());
        } else {
            parts.push(
                button(crumb.name.as_str())
                    .ghost()
                    .disabled(locked)
                    .on(Act::Navigate(crumb.path.clone()))
                    .into(),
            );
        }
    }
    row(parts).gap(Size::Xs).wrap().into()
}

fn clipboard_bar(clip: &ClipboardItem, env: &Env, locked: bool) -> Node {
    let label = text(env.tf("page.clipboardCut", &[("name", &clip.name)])).size(Size::S).tone(Tone::Info);
    let actions = row([
        button(env.t("action.paste")).primary().disabled(locked).on(Act::Paste),
        button(env.t("action.clearClipboard")).ghost().on(Act::ClearClipboard),
    ])
    .gap(Size::Xs)
    .wrap();
    row([Node::from(label), actions.into()])
        .align(Align::Between)
        .gap(Size::S)
        .wrap()
        .card()
        .into()
}

fn confirm_delete_card(name: &str, env: &Env, locked: bool) -> Node {
    let msg = text(env.tf("page.confirmDeleteBody", &[("name", &name)])).tone(Tone::Danger);
    let actions = row([
        button(env.t("action.confirmDelete")).danger().disabled(locked).on(Act::ConfirmDelete),
        button(env.t("action.cancel")).ghost().on(Act::CancelDelete),
    ])
    .gap(Size::Xs)
    .wrap();
    column([Node::from(msg), actions.into()]).gap(Size::Xs).card().into()
}

fn busy_bar(kind: BusyKind, name: &str, env: &Env) -> Node {
    let label = match kind {
        BusyKind::Move => env.tf("page.workingMove", &[("name", &name)]),
        BusyKind::Delete => env.tf("page.workingDelete", &[("name", &name)]),
        BusyKind::Other => env.t("page.workingGeneric").to_owned(),
    };
    row([
        Node::from(text(label).size(Size::S).grow()),
        button(env.t("action.stop")).ghost().on(Act::StopOp).into(),
    ])
    .align(Align::Between)
    .gap(Size::S)
    .wrap()
    .card()
    .into()
}

fn notice_node(notice: &Notice, env: &Env) -> Node {
    let (message, tone) = match notice {
        Notice::Ejected(name) => (env.tf("notice.ejected", &[("name", name)]), Tone::Good),
        Notice::EjectBusy(name) => (env.tf("notice.ejectBusy", &[("name", name)]), Tone::Warn),
        Notice::EjectFailed(name) => (env.tf("notice.ejectFailed", &[("name", name)]), Tone::Danger),
        Notice::CannotRead(name) => (env.tf("notice.cannotRead", &[("name", name)]), Tone::Warn),
        Notice::ListTruncated => (env.t("notice.listTruncated").to_owned(), Tone::Warn),
        Notice::Cut(name) => (env.tf("notice.cut", &[("name", name)]), Tone::Info),
        Notice::Moved(name) => (env.tf("notice.moved", &[("name", name)]), Tone::Good),
        Notice::Renamed(name) => (env.tf("notice.renamed", &[("name", name)]), Tone::Good),
        Notice::Deleted(name) => (env.tf("notice.deleted", &[("name", name)]), Tone::Good),
        Notice::SentToShelf(name) => (env.tf("notice.sentToShelf", &[("name", name)]), Tone::Good),
        Notice::ShelfUnavailable => (env.t("notice.shelfUnavailable").to_owned(), Tone::Warn),
        Notice::ProgramRefused => (env.t("notice.programRefused").to_owned(), Tone::Warn),
        Notice::Stopped => (env.t("notice.stopped").to_owned(), Tone::Dim),
        Notice::Busy => (env.t("notice.busy").to_owned(), Tone::Warn),
        Notice::Error(err) => (error_text(err, env), Tone::Danger),
    };
    text(message).tone(tone).size(Size::S).into()
}

fn error_text(err: &OpError, env: &Env) -> String {
    match err {
        OpError::InvalidName => env.t("notice.invalidName").to_owned(),
        OpError::AlreadyExists => env.t("notice.alreadyExists").to_owned(),
        OpError::IntoSelf => env.t("notice.intoSelf").to_owned(),
        OpError::NotFound => env.t("notice.notFound").to_owned(),
        OpError::OutsideDrive => env.t("notice.outsideDrive").to_owned(),
        OpError::CannotModifyRoot => env.t("notice.cannotModifyRoot").to_owned(),
        OpError::DriveChanged => env.t("notice.driveChanged").to_owned(),
        OpError::CrossDriveUnsupported => env.t("notice.crossDriveUnsupported").to_owned(),
        OpError::DirectoryTooLarge => env.t("notice.directoryTooLarge").to_owned(),
        OpError::UnreadableSubtree => env.t("notice.unreadableSubtree").to_owned(),
        OpError::Cancelled => env.t("notice.stopped").to_owned(),
        OpError::ProgramRefused => env.t("notice.programRefused").to_owned(),
        OpError::Other(detail) => env.tf("notice.actionFailed", &[("detail", detail)]),
    }
}

fn entry_row(
    entry: &StorageEntry,
    safe_for_drag: bool,
    cut_path: Option<&str>,
    locked: bool,
    env: &Env,
) -> Row {
    let mut item = row_item(entry.path.clone(), entry.name.clone())
        .lead(icon(entry.kind.icon()).size(Size::M))
        .on(Act::Activate(entry.path.clone()));
    if cut_path == Some(entry.path.as_str()) {
        item.title[0].tone = Tone::Dim;
    }
    if entry.is_dir {
        item = item.meta(text(env.t("row.folder")).tone(Tone::Dim));
    } else {
        item = item.meta(text(format_bytes(entry.size)).tone(Tone::Dim));
    }
    if entry.is_link {
        item = item.meta(badge(env.t("row.link")).tone(Tone::Dim));
    }
    if safe_for_drag {
        item = item.files([entry.path.clone()]);
    }
    item.menu(entry_menu(entry, locked, env))
}

fn entry_menu(entry: &StorageEntry, locked: bool, env: &Env) -> Menu {
    let mut open_group = Vec::new();
    if !entry.is_dir {
        open_group.push(
            menu_item("open", env.t("action.open"))
                .icon("external-link")
                .disabled(locked)
                .on(Act::OpenEntry),
        );
    }
    open_group.push(
        menu_item("reveal", env.t("action.reveal"))
            .icon("folder-open")
            .disabled(locked)
            .on(Act::RevealEntry),
    );
    open_group.push(
        menu_item("shelf", env.t("action.sendToShelf"))
            .icon("inbox")
            .disabled(locked)
            .on(Act::SendToShelf),
    );
    let edit_group = [
        menu_item("rename", env.t("action.rename"))
            .icon("pencil")
            .disabled(locked)
            .renames(),
        menu_item("cut", env.t("action.cut"))
            .icon("scissors")
            .on(Act::CutEntry),
    ];
    let danger_group = [menu_item("delete", env.t("action.delete"))
        .icon("trash-2")
        .shortcut("Delete")
        .danger()
        .disabled(locked)
        .on(Act::DeleteEntry)];

    menu(env.t("row.menu"), open_group)
        .group("", edit_group)
        .group("", danger_group)
}

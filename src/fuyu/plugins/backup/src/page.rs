use fuyu_plugin::view::{
    Amount, Banner, Clock, Control, EmptyKind, Field, IconSource, List, Node, Section, Size, Tab, Tone, badge, button,
    column, empty, form, menu, menu_item, progress, row, row_item, tabs, text, time_text, toast, toggle,
};
use fuyu_plugin::{Env, Surface};

use crate::model::{BackupKind, BackupRecord, TabId, display_time, format_bytes};
use crate::profile::{ProfilePlan, ProfileProblem};
use crate::settings_backup::{BackupProblem, ParsedSettingsBackup};
use crate::snapshots::MADE_BEFORE_SYNC;
use crate::{Act, Backup, HISTORY_LIST, IMPORT_FORM, Notice, Preview, SNAPSHOT_LIST};

fn reveal_label(env: &Env) -> &str {
    if env.system() == "macos" { env.t("export.revealMac") } else { env.t("export.reveal") }
}

fn kind_label(env: &Env, kind: BackupKind) -> &str {
    match kind {
        BackupKind::Settings => env.t("history.kindSettings"),
        BackupKind::Profile => env.t("history.kindProfile"),
        BackupKind::Archive => env.t("history.kindArchive"),
        BackupKind::Scheduled => env.t("history.kindScheduled"),
    }
}

fn status_node(state: &Backup, env: &Env) -> Option<Node> {
    let notice = state.screen.notice.as_ref()?;
    match notice {
        Notice::Saved { path } => Some(
            row([
                Node::from(text(env.tf("export.saved", &[("path", path)])).tone(Tone::Good).grow()),
                button(reveal_label(env)).icon("folder-open").on(Act::Reveal(path.clone())).into(),
            ])
            .gap(Size::S)
            .wrap()
            .padded()
            .card()
            .into(),
        ),
        Notice::Packed { path, files, left_out, left_out_total } => {
            let msg = if *left_out_total > 0 {
                let names = left_out.join(", ");
                env.tf("export.packedLeftOut", &[("path", path), ("count", left_out_total), ("names", &names)])
            } else {
                env.tf("export.packed", &[("path", path), ("files", files)])
            };
            Some(
                row([
                    Node::from(text(msg).tone(Tone::Good).grow()),
                    button(reveal_label(env)).icon("folder-open").on(Act::Reveal(path.clone())).into(),
                ])
                .gap(Size::S)
                .wrap()
                .padded()
                .card()
                .into(),
            )
        }
        Notice::VerifyOk { files, bytes } => {
            let size = format_bytes(*bytes);
            Some(
                column([Node::from(
                    text(env.tf("snapshots.verifyOk", &[("files", files), ("size", &size)])).tone(Tone::Good),
                )])
                .padded()
                .card()
                .into(),
            )
        }
        Notice::Info(msg) => Some(column([Node::from(text(msg.as_str()).tone(Tone::Info))]).padded().card().into()),
        Notice::Error(why) => Some(
            column([Node::from(text(env.tf("error.prefix", &[("why", why)])).tone(Tone::Danger))])
                .padded()
                .card()
                .into(),
        ),
    }
}

fn export_tab(state: &Backup, env: &Env) -> Vec<Node> {
    let mut parts: Vec<Node> = Vec::new();
    let busy = state.screen.busy;

    let mut actions = vec![
        Node::from(button(env.t("export.settings")).primary().icon("download").busy(busy).on(Act::ExportSettings)),
        button(env.t("export.profile")).icon("file-down").busy(busy).on(Act::ExportProfile).into(),
        button(env.t("export.runNow")).icon("clock").busy(busy).on(Act::RunScheduledNow).into(),
    ];
    if !state.history.is_empty() {
        actions.push(button(env.t("export.zip")).icon("archive").busy(busy).on(Act::PackLatest).into());
    }
    let mut export_card =
        column([Node::from(text(env.t("export.hint")).dim().size(Size::S)), row(actions).gap(Size::S).wrap().into()])
            .gap(Size::S)
            .title(env.t("export.title"))
            .padded()
            .card();
    if busy {
        export_card = export_card.push(progress(env.t("export.busy"), Amount::Value(0.5)));
    }
    parts.push(export_card.into());

    let enabled: bool = env.setting("scheduleEnabled");
    let keep: u32 = env.setting("scheduleKeep");
    let keep = if keep == 0 { 5 } else { keep };
    let mut sched_rows: Vec<Node> = vec![Node::from(
        row([
            Node::from(badge(if enabled { env.t("schedule.on") } else { env.t("schedule.off") }).tone(if enabled {
                Tone::Good
            } else {
                Tone::Dim
            })),
            text(env.tf("schedule.keep", &[("count", &keep)])).dim().size(Size::S).into(),
        ])
        .gap(Size::S)
        .wrap(),
    )];
    if enabled {
        if let Some(next_ms) = state.next_run_ms {
            sched_rows.push(
                row([
                    Node::from(text(env.t("schedule.next")).dim().size(Size::S)),
                    time_text(Clock::At { at: next_ms, zone: String::new() }).size(Size::S).into(),
                ])
                .gap(Size::S)
                .wrap()
                .into(),
            );
        }
    } else {
        sched_rows.push(text(env.t("schedule.offHint")).dim().size(Size::S).into());
    }
    if let Some(last_ms) = state.last_scheduled_ms {
        sched_rows.push(
            row([
                Node::from(text(env.t("schedule.last")).dim().size(Size::S)),
                time_text(Clock::Ago(last_ms)).tone(Tone::Dim).size(Size::S).into(),
            ])
            .gap(Size::S)
            .wrap()
            .into(),
        );
    } else {
        sched_rows.push(text(env.t("schedule.never")).dim().size(Size::S).into());
    }
    if let Some(err) = &state.last_scheduled_error {
        sched_rows.push(text(env.tf("schedule.retrying", &[("why", err)])).tone(Tone::Warn).size(Size::S).into());
    }
    parts.push(column(sched_rows).gap(Size::Xs).title(env.t("schedule.title")).padded().card().into());

    let visible_history: Vec<&BackupRecord> =
        state.history.iter().filter(|r| state.screen.pending_delete.as_ref().is_none_or(|d| d.id != r.id)).collect();
    if visible_history.is_empty() {
        parts.push(empty(env.t("history.empty")).hint(env.t("history.emptyHint")).icon("archive").into());
    } else {
        let reveal_text = if env.system() == "macos" { env.t("history.revealMac") } else { env.t("history.reveal") };
        let list_node = List::of(
            HISTORY_LIST,
            visible_history.into_iter().map(|rec| {
                let kind = kind_label(env, rec.kind);
                let meta_str = format!("{} · {}", kind, format_bytes(rec.size));
                let mut item = row_item(rec.id.as_str(), rec.name.as_str())
                    .meta(text(meta_str).dim().size(Size::S))
                    .trail(time_text(Clock::Ago(rec.created_ms)).tone(Tone::Dim).size(Size::S))
                    .on(Act::LoadRecord(rec.id.clone()));
                if rec.pinned {
                    item = item.trail(badge(env.t("history.pinned")).tone(Tone::Accent));
                }
                let pin_label = if rec.pinned { env.t("history.unpin") } else { env.t("history.pin") };
                let row_menu = menu(
                    env.t("history.menu"),
                    [
                        menu_item("open", env.t("history.open")).icon("eye").on(Act::LoadRecord(rec.id.clone())),
                        menu_item("pin", pin_label).icon("pin").on(Act::TogglePin(rec.id.clone())),
                        menu_item("reveal", reveal_text).icon("folder-open").on(Act::Reveal(rec.path.clone())),
                        menu_item("delete", env.t("history.delete"))
                            .icon("trash-2")
                            .danger()
                            .on(Act::StageDelete(rec.id.clone())),
                    ],
                );
                item.menu(row_menu)
            }),
        )
        .empty(empty(env.t("history.empty")));
        parts.push(column([Node::from(list_node)]).title(env.t("history.title")).into());
    }
    parts
}

fn problem_text(env: &Env, problem: BackupProblem) -> &str {
    match problem {
        BackupProblem::TooLarge => env.t("settingsPreview.tooLarge"),
        BackupProblem::NotJson => env.t("settingsPreview.notJson"),
        BackupProblem::NotBackup => env.t("settingsPreview.notBackup"),
        BackupProblem::NewerVersion => env.t("settingsPreview.newerVersion"),
        BackupProblem::Empty => env.t("settingsPreview.empty"),
    }
}

fn profile_problem_text(env: &Env, problem: ProfileProblem) -> &str {
    match problem {
        ProfileProblem::TooLarge => env.t("profilePreview.tooLarge"),
        ProfileProblem::NotJson => env.t("profilePreview.notJson"),
        ProfileProblem::NotProfile => env.t("profilePreview.notProfile"),
        ProfileProblem::NewerVersion(_) => env.t("profilePreview.newerVersion"),
    }
}

fn settings_preview_card(path: &str, parsed: &ParsedSettingsBackup, env: &Env) -> Node {
    let mut rows: Vec<Node> = vec![
        Node::from(text(path).dim().size(Size::S)),
        text(env.tf("settingsPreview.keys", &[("count", &parsed.keys.len())])).into(),
    ];
    let switch_count = parsed.switches.plugins.len() + parsed.switches.configs.len();
    if switch_count > 0 {
        rows.push(text(env.tf("settingsPreview.switches", &[("count", &switch_count)])).dim().size(Size::S).into());
    }
    if parsed.legacy_format {
        rows.push(badge(env.t("settingsPreview.legacy")).tone(Tone::Info).into());
    }
    rows.push(
        row([
            Node::from(
                button(env.t("settingsPreview.confirm"))
                    .primary()
                    .confirm(env.t("settingsPreview.confirmAsk"))
                    .on(Act::ConfirmRestoreSettings),
            ),
            button(env.t("import.clear")).on(Act::ClearPreview).into(),
        ])
        .gap(Size::S)
        .wrap()
        .into(),
    );
    column(rows).gap(Size::S).title(env.t("settingsPreview.title")).padded().card().into()
}

fn platform_label<'a>(env: &'a Env, platform: &str) -> &'a str {
    match platform {
        "windows" => env.t("profilePreview.platformWindows"),
        "macos" => env.t("profilePreview.platformMac"),
        "linux" => env.t("profilePreview.platformLinux"),
        _ => env.t("profilePreview.platformOther"),
    }
}

fn profile_preview_card(state: &Backup, name: &str, plan: &ProfilePlan, env: &Env) -> Node {
    let mut rows: Vec<Node> =
        vec![Node::from(text(env.tf("profilePreview.from", &[("source", &name)])).dim().size(Size::S))];
    if !plan.from_app.is_empty() {
        let plat = platform_label(env, &plan.from_platform);
        rows.push(
            text(env.tf("profilePreview.madeOn", &[("app", &plan.from_app), ("platform", &plat)]))
                .dim()
                .size(Size::S)
                .into(),
        );
    }
    if plan.is_empty() {
        rows.push(text(env.t("profilePreview.nothing")).dim().into());
    } else {
        if !plan.install.is_empty() {
            rows.push(text(env.tf("profilePreview.install", &[("count", &plan.install.len())])).bold().into());
            for p in &plan.install {
                let extra = if plan.newer_major.contains(&p.id) {
                    format!("{} · {}", p.id, env.t("profilePreview.newerMajor"))
                } else {
                    p.id.clone()
                };
                rows.push(text(extra).size(Size::S).into());
            }
        }
        if !plan.manual.is_empty() {
            rows.push(text(env.tf("profilePreview.manual", &[("count", &plan.manual.len())])).bold().into());
            rows.push(text(env.t("profilePreview.manualHint")).dim().size(Size::S).into());
            for p in &plan.manual {
                rows.push(text(p.id.as_str()).size(Size::S).into());
            }
        }
        if !plan.switches.is_empty() {
            rows.push(text(env.tf("profilePreview.switches", &[("count", &plan.switches.len())])).size(Size::S).into());
        }
        if !plan.configs.is_empty() {
            rows.push(
                text(env.tf("profilePreview.pluginConfigs", &[("count", &plan.configs.len())])).size(Size::S).into(),
            );
        }
        if !plan.builtins.is_empty() {
            rows.push(text(env.tf("profilePreview.builtins", &[("count", &plan.builtins.len())])).size(Size::S).into());
        }
        if !plan.settings.is_empty() {
            let fields = plan.setting_change_count();
            rows.push(
                text(env.tf("profilePreview.settings", &[("fields", &fields), ("keys", &plan.settings.len())]))
                    .size(Size::S)
                    .into(),
            );
        }
        if !plan.shortcuts.is_empty() {
            rows.push(
                text(env.tf("profilePreview.shortcuts", &[("count", &plan.shortcuts.len())])).size(Size::S).into(),
            );
        }
    }

    if !plan.addresses.is_empty() {
        let mut addr_nodes: Vec<Node> =
            vec![Node::from(text(env.t("profilePreview.addressesHint")).dim().size(Size::S))];
        for addr in &plan.addresses {
            let val = if addr.value.is_empty() { env.t("profilePreview.emptyAddress") } else { addr.value.as_str() };
            let detail = match &addr.current {
                Some(cur) if !cur.is_empty() => format!("{} · {}: {} -> {}", addr.id, addr.key, cur, val),
                _ => format!("{} · {}: {}", addr.id, addr.key, val),
            };
            addr_nodes.push(text(detail).size(Size::S).into());
        }
        let mut held_ids: Vec<String> = plan.addresses.iter().filter(|a| a.held).map(|a| a.id.clone()).collect();
        held_ids.sort();
        held_ids.dedup();
        for id in held_ids {
            let weaker = plan.addresses.iter().any(|a| a.id == id && a.weaker);
            let label = if weaker {
                env.tf("profilePreview.moveSecure", &[("name", &id)])
            } else {
                env.tf("profilePreview.moveAddress", &[("name", &id)])
            };
            let checked = state.screen.moved_addresses.contains(&id);
            addr_nodes.push(toggle(label, checked).on(Act::ToggleMoveAddress(id)).into());
        }
        rows.push(column(addr_nodes).gap(Size::Xs).title(env.t("profilePreview.addresses")).padded().card().into());
    }

    if !plan.set_again.is_empty() {
        let mut again_nodes: Vec<Node> =
            vec![Node::from(text(env.t("profilePreview.setAgainHint")).dim().size(Size::S))];
        for item in &plan.set_again {
            again_nodes.push(text(format!("{}: {}", item.id, item.keys.join(", "))).size(Size::S).into());
        }
        rows.push(column(again_nodes).gap(Size::Xs).title(env.t("profilePreview.setAgain")).padded().card().into());
    }

    if plan.skipped.shortcuts > 0 {
        rows.push(
            text(env.tf("profilePreview.skippedShortcuts", &[("count", &plan.skipped.shortcuts)]))
                .dim()
                .size(Size::S)
                .into(),
        );
    }
    if !plan.skipped.storage.is_empty() {
        rows.push(
            text(env.tf("profilePreview.skippedStorage", &[("count", &plan.skipped.storage.len())]))
                .dim()
                .size(Size::S)
                .into(),
        );
    }
    rows.push(text(env.t("profilePreview.keeps")).dim().size(Size::S).into());
    let sig_warn = if plan.skipped.signature {
        env.t("profilePreview.signatureUnchecked")
    } else {
        env.t("profilePreview.unsigned")
    };
    rows.push(text(sig_warn).tone(Tone::Warn).size(Size::S).into());

    let mut btns = vec![Node::from(button(env.t("import.clear")).on(Act::ClearPreview))];
    if !plan.is_empty() {
        btns.insert(
            0,
            Node::from(
                button(env.t("profilePreview.apply"))
                    .primary()
                    .confirm(env.t("profilePreview.applyAsk"))
                    .on(Act::ConfirmApplyProfile),
            ),
        );
    }
    rows.push(row(btns).gap(Size::S).wrap().into());
    column(rows).gap(Size::S).title(env.t("profilePreview.title")).padded().card().into()
}

fn import_tab(state: &Backup, env: &Env) -> Vec<Node> {
    let mut parts: Vec<Node> = Vec::new();
    let import_form = form([Section {
        title: env.t("import.title").to_owned(),
        hint: env.t("import.hint").to_owned(),
        rows: vec![
            Field::new(
                "pick",
                env.t("import.pick"),
                Control::Path { value: state.screen.import_path.clone(), folder: false },
            ),
            Field::new(
                "path",
                env.t("import.path"),
                Control::Text {
                    value: state.screen.import_path.clone(),
                    placeholder: env.t("import.pathPlaceholder").to_owned(),
                },
            ),
            Field::new("load", env.t("import.load"), Control::Button { label: env.t("import.load").to_owned() }),
        ],
    }])
    .on(Act::ImportForm);
    let _ = IMPORT_FORM;
    parts.push(import_form.into());

    if state.screen.busy {
        parts.push(empty(env.t("import.reading")).kind(EmptyKind::Loading).into());
        return parts;
    }

    match &state.screen.preview {
        None => parts.push(empty(env.t("import.empty")).hint(env.t("import.emptyHint")).icon("file-up").into()),
        Some(Preview::SettingsError(problem)) => {
            parts.push(empty(problem_text(env, *problem)).kind(EmptyKind::Failed).into());
        }
        Some(Preview::ProfileError(problem)) => {
            parts.push(empty(profile_problem_text(env, *problem)).kind(EmptyKind::Failed).into());
        }
        Some(Preview::Settings { path, parsed }) => {
            parts.push(settings_preview_card(path, parsed, env));
        }
        Some(Preview::Profile { name, plan, .. }) => {
            parts.push(profile_preview_card(state, name, plan, env));
        }
    }
    parts
}

fn snapshots_tab(state: &Backup, env: &Env) -> Vec<Node> {
    let mut parts: Vec<Node> = Vec::new();
    let header = column([
        Node::from(text(env.t("snapshots.hint")).dim().size(Size::S)),
        row([Node::from(
            button(env.t("snapshots.refresh")).icon("refresh-cw").busy(state.screen.busy).on(Act::RefreshSnapshots),
        )])
        .wrap()
        .into(),
    ])
    .gap(Size::S)
    .title(env.t("snapshots.title"))
    .padded()
    .card();
    parts.push(header.into());

    if let Some(pending) = &state.screen.snapshots.pending_restore {
        parts.push(
            column([Node::from(text(env.tf("snapshots.pending", &[("id", pending)])).tone(Tone::Info))])
                .padded()
                .card()
                .into(),
        );
    }
    if !state.screen.snapshots.broken_files.is_empty() {
        let files = state.screen.snapshots.broken_files.join(", ");
        parts.push(
            column([Node::from(text(env.tf("snapshots.broken", &[("files", &files)])).tone(Tone::Danger))])
                .padded()
                .card()
                .into(),
        );
    }

    if state.screen.snapshots.snapshots.is_empty() {
        parts.push(empty(env.t("snapshots.empty")).hint(env.t("snapshots.emptyHint")).icon("history").into());
    } else {
        let list_node = List::of(
            SNAPSHOT_LIST,
            state.screen.snapshots.snapshots.iter().map(|snap| {
                let title = if snap.to_version == MADE_BEFORE_SYNC {
                    env.tf("snapshots.beforeSync", &[("from", &snap.from_version)])
                } else {
                    env.tf("snapshots.item", &[("from", &snap.from_version), ("to", &snap.to_version)])
                };
                let size = format_bytes(snap.size);
                let offset_ms = (env.local_ms() as i64).saturating_sub(env.now_ms() as i64);
                let local_created = snap.created_at.saturating_add(offset_ms).max(0) as u64;
                let time = display_time(local_created);
                let mut meta_str =
                    format!("{time} · {}", env.tf("snapshots.meta", &[("size", &size), ("files", &snap.files)]));
                if !snap.skipped.is_empty() {
                    meta_str.push_str(" · ");
                    meta_str.push_str(&env.tf("snapshots.skipped", &[("count", &snap.skipped.len())]));
                }
                let ask = env.tf("snapshots.restoreAsk", &[("time", &time), ("label", &title)]);
                row_item(snap.id.as_str(), title)
                    .meta(text(meta_str).dim().size(Size::S))
                    .trail(
                        button(env.t("snapshots.verify"))
                            .busy(state.screen.verifying.as_deref() == Some(snap.id.as_str()))
                            .on(Act::VerifySnapshot(snap.id.clone())),
                    )
                    .trail(
                        button(env.t("snapshots.restore"))
                            .primary()
                            .confirm(ask)
                            .on(Act::RequestRestoreSnapshot(snap.id.clone())),
                    )
            }),
        )
        .empty(empty(env.t("snapshots.empty")));
        parts.push(list_node.into());
    }
    parts
}

pub fn page(state: &Backup, env: &Env, _surface: &Surface) -> Node {
    let tab_bar = tabs(
        state.tab.as_str(),
        [
            Tab { id: TabId::Export.as_str().into(), label: env.t("tab.export").into(), count: None, dot: false },
            Tab { id: TabId::Import.as_str().into(), label: env.t("tab.import").into(), count: None, dot: false },
            Tab {
                id: TabId::Snapshots.as_str().into(),
                label: env.t("tab.snapshots").into(),
                count: (!state.screen.snapshots.snapshots.is_empty())
                    .then_some(state.screen.snapshots.snapshots.len() as u32),
                dot: !state.screen.snapshots.broken_files.is_empty(),
            },
        ],
    )
    .name(env.t("tab.export"))
    .on(Act::Tab);

    let mut nodes: Vec<Node> = vec![Node::from(tab_bar)];
    if let Some(notice) = status_node(state, env) {
        nodes.push(notice);
    }
    match state.tab {
        TabId::Export => nodes.extend(export_tab(state, env)),
        TabId::Import => nodes.extend(import_tab(state, env)),
        TabId::Snapshots => nodes.extend(snapshots_tab(state, env)),
    }
    if let Some(pending) = &state.screen.pending_delete {
        nodes.push(
            toast(format!("delete-{}", pending.id), env.tf("history.deletedToast", &[("name", &pending.name)]))
                .label(env.t("history.undo"))
                .undo(Act::UndoDelete)
                .gone(Act::CommitDelete)
                .seconds(6)
                .into(),
        );
    }
    column(nodes).gap(Size::M).into()
}

pub fn done_banner(path: &str, env: &Env) -> Banner {
    Banner {
        title: env.t("banner.doneTitle").to_owned(),
        body: env.tf("banner.doneBody", &[("path", &path)]),
        icon: Some(IconSource::Name("check-circle".into())),
        buttons: vec![button(env.t("banner.reveal")).on(Act::Reveal(path.to_owned()))],
        ttl_ms: 8_000,
        ..Banner::default()
    }
}

pub fn fail_banner(why: &str, env: &Env) -> Banner {
    Banner {
        title: env.t("banner.failTitle").to_owned(),
        body: env.tf("banner.failBody", &[("why", &why)]),
        icon: Some(IconSource::Name("alert-triangle".into())),
        buttons: vec![button(env.t("banner.retry")).primary().on(Act::RunScheduledNow)],
        ttl_ms: 12_000,
        ..Banner::default()
    }
}

use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::view::{
    Align, Control, Field, Opt, Section, Size, Tone, badge, button, choice, column, form, icon,
    preview, row, text,
};
use fuyu_plugin::{Env, Node};
use serde::{Deserialize, Serialize};

use crate::detect::{AlertKind, AlertKinds, Detected, StartedMode, TEST_SESSION_PREFIX, WaitingKind};
use crate::sounds::{BUILTIN_PACK, SoundEvent, SoundPrefs, local_minutes_of};
use crate::stack::{NoticeDwell, NoticeEntry, NoticeStay, add_notices};
use crate::view::{
    banner_heading, body_node, decorated_title, entry_icon, entry_tone, state_label,
};
use crate::{Act, AgentNotices};

const PREVIEW_WIDTH: u32 = 480;
const PREVIEW_HEIGHT: u32 = 168;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PreviewEvent {
    #[default]
    Approval,
    Question,
    YourTurn,
    Done,
    Failed,
    Started,
    Stack,
}

impl PreviewEvent {
    pub const ALL: [Self; 7] = [
        Self::Approval,
        Self::Question,
        Self::YourTurn,
        Self::Done,
        Self::Failed,
        Self::Started,
        Self::Stack,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Approval => "approval",
            Self::Question => "question",
            Self::YourTurn => "yourTurn",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Started => "started",
            Self::Stack => "stack",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|ev| ev.id() == raw)
    }

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Approval => "preview.evApproval",
            Self::Question => "preview.evQuestion",
            Self::YourTurn => "preview.evYourTurn",
            Self::Done => "preview.evDone",
            Self::Failed => "preview.evFailed",
            Self::Started => "preview.evStarted",
            Self::Stack => "preview.evStack",
        }
    }

    pub const fn sound(self) -> SoundEvent {
        match self {
            Self::Approval => SoundEvent::Approval,
            Self::Question | Self::YourTurn => SoundEvent::Question,
            Self::Done => SoundEvent::Complete,
            Self::Failed | Self::Stack => SoundEvent::Error,
            Self::Started => SoundEvent::Start,
        }
    }
}

pub fn sample_detected(event: PreviewEvent, id_num: u64, now_ms: u64, env: &Env) -> Vec<Detected> {
    let make = |suffix: &str, agent: &str, status: Status, title_key: &str, detail_key: &str| {
        Session {
            id: format!("{TEST_SESSION_PREFIX}{id_num}-{suffix}"),
            agent: agent.to_owned(),
            title: env.t(title_key).to_owned(),
            folder: "/projects/fuyu".to_owned(),
            status,
            detail: env.t(detail_key).to_owned(),
            started_ms: now_ms.saturating_sub(20_000),
            updated_ms: now_ms,
            turn_ms: now_ms.saturating_sub(12_000),
            last_prompt: env.t("preview.samplePrompt").to_owned(),
            listed: true,
            unseen: true,
            ..Session::default()
        }
    };
    match event {
        PreviewEvent::Approval => {
            let session = make(
                "approval",
                "codex",
                Status::Waiting,
                "preview.sampleApprovalTitle",
                "preview.sampleApprovalDetail",
            );
            vec![Detected {
                key: format!("codex:{}", session.id),
                kind: AlertKind::Waiting,
                waiting: Some(WaitingKind::Approval),
                session,
                reminded_ms: None,
            }]
        }
        PreviewEvent::Question => {
            let session = make(
                "question",
                "claudeCode",
                Status::Waiting,
                "preview.sampleQuestionTitle",
                "preview.sampleQuestionDetail",
            );
            vec![Detected {
                key: format!("claudeCode:{}", session.id),
                kind: AlertKind::Waiting,
                waiting: Some(WaitingKind::Question),
                session,
                reminded_ms: None,
            }]
        }
        PreviewEvent::YourTurn => {
            let session = make(
                "turn",
                "claudeCode",
                Status::Done,
                "preview.sampleYourTurnTitle",
                "preview.sampleYourTurnDetail",
            );
            vec![Detected {
                key: format!("claudeCode:{}", session.id),
                kind: AlertKind::Waiting,
                waiting: Some(WaitingKind::YourTurn),
                session,
                reminded_ms: None,
            }]
        }
        PreviewEvent::Done => {
            let session = make(
                "done",
                "claudeCode",
                Status::Done,
                "preview.sampleDoneTitle",
                "preview.sampleDoneDetail",
            );
            vec![Detected {
                key: format!("claudeCode:{}", session.id),
                kind: AlertKind::Completed,
                waiting: None,
                session,
                reminded_ms: None,
            }]
        }
        PreviewEvent::Failed => {
            let session = make(
                "failed",
                "kimiCode",
                Status::Failed,
                "preview.sampleFailedTitle",
                "preview.sampleFailedDetail",
            );
            vec![Detected {
                key: format!("kimiCode:{}", session.id),
                kind: AlertKind::Failed,
                waiting: None,
                session,
                reminded_ms: None,
            }]
        }
        PreviewEvent::Started => {
            let session = make(
                "started",
                "claudeCode",
                Status::Working,
                "preview.sampleStartedTitle",
                "preview.sampleStartedDetail",
            );
            vec![Detected {
                key: format!("claudeCode:{}", session.id),
                kind: AlertKind::Started,
                waiting: None,
                session,
                reminded_ms: None,
            }]
        }
        PreviewEvent::Stack => {
            let mut all = sample_detected(PreviewEvent::Failed, id_num, now_ms, env);
            all.extend(sample_detected(PreviewEvent::YourTurn, id_num, now_ms, env));
            all.extend(sample_detected(PreviewEvent::Done, id_num, now_ms, env));
            all
        }
    }
}

pub fn preview_switched_off<'a>(
    event: PreviewEvent,
    kinds: &AlertKinds,
    env: &'a Env,
) -> Option<&'a str> {
    match event {
        PreviewEvent::Approval if !kinds.approval => Some(env.t("preview.offApproval")),
        PreviewEvent::Question | PreviewEvent::YourTurn if !kinds.question => {
            Some(env.t("preview.offQuestion"))
        }
        PreviewEvent::Done if !kinds.completed => Some(env.t("preview.offDone")),
        PreviewEvent::Failed if !kinds.failed => Some(env.t("preview.offFailed")),
        PreviewEvent::Started
            if matches!(kinds.started, StartedMode::Off | StartedMode::Hidden) =>
        {
            Some(env.t("preview.offStarted"))
        }
        PreviewEvent::Stack if !kinds.failed && !kinds.question && !kinds.completed => {
            Some(env.t("preview.offDone"))
        }
        _ => None,
    }
}

fn preview_stage_tree(entries: &[NoticeEntry], off_reason: Option<&str>, env: &Env) -> Node {
    if let Some(why) = off_reason {
        return column([
            Node::from(icon("bell-off").tone(Tone::Dim)),
            text(why).dim().size(Size::S).lines(3).into(),
        ])
        .gap(Size::S)
        .card()
        .into();
    }
    let Some(top) = entries.first() else {
        return column([text(env.t("recent.empty"))]).card().into();
    };
    let style: String = env.setting("agentNoticeStyle");
    let stack_mode: String = env.setting("agentNoticeStack");
    let heading = banner_heading(top, &style, entries.len(), &stack_mode, env);
    let tone = entry_tone(top.kind);
    let head = row([
        Node::from(icon(entry_icon(top.kind, top.waiting)).tone(tone)),
        text(heading).bold().grow().into(),
        badge(state_label(top.kind, top.waiting, env)).tone(tone).into(),
    ])
    .align(Align::Center)
    .gap(Size::S);
    let mut card = column([Node::from(head)]).gap(Size::Xs).card();
    if style != "compact" {
        card = card.push(text(decorated_title(&top.session, env)).size(Size::S).bold().lines(1));
    }
    if env.setting::<String>("agentNoticeMeta") == "inline" && !top.session.last_prompt.is_empty() {
        card = card.push(
            text(env.tf("banner.you", &[("prompt", &top.session.last_prompt)]))
                .dim()
                .size(Size::Xs)
                .lines(1),
        );
    }
    card.push(body_node(&top.session.detail, top.waiting, top.kind, env))
        .into()
}

pub fn preview_page(state: &AgentNotices, env: &Env) -> Node {
    let kinds = state.read_kinds(env);
    let dwell = NoticeDwell::read(env);
    let sound_prefs = SoundPrefs::read(env);
    let options = PreviewEvent::ALL.map(|ev| Opt::new(ev.id(), env.t(ev.label_key())));
    let picker = choice(env.t("preview.eventLabel"), options)
        .pick(state.preview_event.id())
        .on(Act::PickPreview);

    let mut seq = 0_u64;
    let mut sample_entries = Vec::new();
    let detected = sample_detected(state.preview_event, 0, env.now_ms(), env);
    add_notices(&mut sample_entries, detected, &dwell, env.now_ms(), false, &mut seq);
    for entry in &mut sample_entries {
        if matches!(entry.waiting, Some(WaitingKind::Approval | WaitingKind::Question)) {
            entry.stay = NoticeStay::Handled;
        }
    }
    let off_reason = preview_switched_off(state.preview_event, &kinds, env);
    let stage = preview(
        env.t("preview.name"),
        PREVIEW_WIDTH,
        PREVIEW_HEIGHT,
        preview_stage_tree(&sample_entries, off_reason, env),
    )
    .most(0.95);

    let stay_text = match sample_entries.first().map(|e| e.stay).unwrap_or(NoticeStay::Looked) {
        NoticeStay::Handled => env.t("preview.stayHandled").to_owned(),
        NoticeStay::Looked => env.t("preview.stayLooked").to_owned(),
        NoticeStay::Timed(ms) => env.tf("preview.staySeconds", &[("seconds", &(ms / 1_000))]),
    };
    let sound_ev = state.preview_event.sound();
    let local_mins = local_minutes_of(state.effective_local_ms(env));
    let sound_text = if sound_prefs.audible(sound_ev, local_mins) {
        env.tf("preview.soundOn", &[("name", &env.t(sound_ev.label_key()))])
    } else {
        env.t("preview.soundOff").to_owned()
    };
    let click_text = if env.setting::<String>("agentNoticeClick") == "page" {
        env.t("preview.clickPage")
    } else {
        env.t("preview.clickWindow")
    };

    let mut meta_notes = vec![
        Node::from(badge(stay_text)),
        badge(sound_text).into(),
        badge(click_text).into(),
    ];
    if dwell.hover_hold {
        meta_notes.push(
            badge(env.tf("preview.hoverNote", &[("after", &(dwell.after_hover_ms / 1_000))])).into(),
        );
    }
    let remind_s: u64 = env.setting("agentRemindSeconds");
    if remind_s > 0
        && matches!(
            state.preview_event,
            PreviewEvent::Approval | PreviewEvent::Question | PreviewEvent::YourTurn
        )
    {
        meta_notes.push(badge(env.tf("preview.remindNote", &[("seconds", &remind_s)])).into());
    }

    let buttons = row([
        Node::from(
            button(env.t("preview.audition"))
                .icon("volume-2")
                .on(Act::AuditionPreview),
        ),
        button(env.t("preview.tryIsland"))
            .primary()
            .icon("bell")
            .on(Act::TryOnIsland)
            .into(),
    ])
    .wrap()
    .gap(Size::S);

    let mut page = column([
        Node::from(text(env.t("preview.section")).bold()),
        picker.into(),
        stage.into(),
        row(meta_notes).wrap().gap(Size::Xs).into(),
        buttons.into(),
    ])
    .gap(Size::S)
    .padded();

    if let Some((note, tone)) = &state.preview_note {
        page = page.push(text(note.as_str()).tone(*tone).size(Size::S).lines(3));
    }
    page.into()
}

pub fn sounds_page(state: &AgentNotices, env: &Env) -> Node {
    let mut pack_opts = vec![Opt::new(BUILTIN_PACK, env.t("sounds.builtinPack"))];
    for pack in &state.packs {
        pack_opts.push(Opt::new(pack.id.clone(), pack.display_name(env.locale())));
    }
    let selected_pack = if state.pack == BUILTIN_PACK
        || state.packs.iter().any(|p| p.id == state.pack)
    {
        state.pack.clone()
    } else {
        BUILTIN_PACK.to_owned()
    };
    let pack_section = Section {
        title: env.t("sounds.packSection").to_owned(),
        hint: env.t("sounds.packSectionHint").to_owned(),
        rows: vec![Field::new(
            "pack",
            env.t("sounds.packChoice"),
            Control::Choice {
                options: pack_opts,
                value: selected_pack,
            },
        )],
    };

    let event_rows: Vec<Field> = SoundEvent::ALL
        .into_iter()
        .map(|ev| {
            Field::new(
                format!("audition:{}", ev.name()),
                env.t(ev.label_key()),
                Control::Button {
                    label: env.t("sounds.play").to_owned(),
                },
            )
        })
        .collect();
    let events_section = Section {
        title: env.t("sounds.eventsSection").to_owned(),
        hint: env.t("sounds.eventsHint").to_owned(),
        rows: event_rows,
    };

    let open_label = if env.system() == "macos" {
        env.t("sounds.openFolderMac")
    } else {
        env.t("sounds.openFolder")
    };
    let mut pack_rows = vec![Field::new(
        "import",
        env.t("sounds.importFolder"),
        Control::Path {
            value: String::new(),
            folder: true,
        },
    )];
    if state.packs.is_empty() {
        pack_rows.push(Field::new(
            "packs-empty",
            env.t("sounds.packsEmpty"),
            Control::Status {
                text: env.t("sounds.packsNone").to_owned(),
                tone: Tone::Dim,
            },
        ));
    } else {
        for pack in &state.packs {
            let count = pack.sounds.len();
            let mut meta = if !pack.author.is_empty() && !pack.license.is_empty() {
                env.tf(
                    "sounds.packMeta",
                    &[
                        ("author", &pack.author),
                        ("license", &pack.license),
                        ("count", &count),
                    ],
                )
            } else {
                env.tf("sounds.packCountOnly", &[("count", &count)])
            };
            if pack.legacy {
                meta = format!("{meta} · {}", env.t("sounds.legacyTag"));
            }
            let title = format!("{}（{meta}）", pack.display_name(env.locale()));
            pack_rows.push(Field::new(
                format!("open:{}", pack.id),
                title,
                Control::Button {
                    label: open_label.to_owned(),
                },
            ));
            pack_rows.push(Field::new(
                format!("ask-remove:{}", pack.id),
                env.tf("sounds.removePack", &[("name", &pack.display_name(env.locale()))]),
                Control::Button {
                    label: env.t("sounds.deleteBtn").to_owned(),
                },
            ));
        }
    }
    let packs_section = Section {
        title: env.t("sounds.packsTitle").to_owned(),
        hint: env.t("sounds.packsHint").to_owned(),
        rows: pack_rows,
    };

    let mut parts: Vec<Node> = Vec::new();
    if let Some((note, tone)) = &state.pack_note {
        parts.push(text(note.as_str()).tone(*tone).size(Size::S).lines(3).into());
    }
    if let Some(target_id) = &state.confirm_remove
        && let Some(pack) = state.packs.iter().find(|p| &p.id == target_id)
    {
        let ask_card = column([
            Node::from(
                text(env.tf(
                    "sounds.confirmRemove",
                    &[("name", &pack.display_name(env.locale()))],
                ))
                .bold()
                .tone(Tone::Danger),
            ),
            row([
                Node::from(
                    button(env.t("sounds.confirmDeleteBtn"))
                        .danger()
                        .on(Act::ConfirmRemovePack(pack.id.clone())),
                ),
                button(env.t("sounds.cancelBtn"))
                    .ghost()
                    .on(Act::CancelRemovePack)
                    .into(),
            ])
            .wrap()
            .gap(Size::S)
            .into(),
        ])
        .gap(Size::S)
        .card();
        parts.push(ask_card.into());
    }
    parts.push(form([pack_section, events_section, packs_section]).on(Act::SoundForm).into());
    column(parts).gap(Size::S).into()
}

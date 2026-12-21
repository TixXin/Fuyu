use crate::plugin_kernel::view_ir::{
    is_safe_http_url, StackDirection, SurfaceId, ViewAction, ViewActionDispatch, ViewBlock, ViewControl, ViewDocument, ViewListItem, ViewText, ViewTone, MAX_STACK_DEPTH, VIEW_PROTOCOL_VERSION,
};

use super::cards::{CardAction, CardBody, CardButton, CardItem, Tone, MAX_CAPTION, MAX_ID, MAX_LABEL, MAX_TITLE, MAX_VALUE};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AllowedCardAction {
    pub(crate) id: String,
    pub(crate) dispatch: ViewActionDispatch,
}

fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

fn optional_text(value: Option<&ViewText>, locale: &str, max: usize) -> Option<String> {
    let resolved = cut(&value?.resolve(locale), max);
    (!resolved.is_empty()).then_some(resolved)
}

fn clean_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty() && trimmed.chars().count() <= MAX_ID && !trimmed.contains('\n')).then(|| trimmed.to_string())
}

pub(crate) fn view_tone_to_card_tone(tone: Option<ViewTone>) -> Option<Tone> {
    tone.map(|tone| match tone {
        ViewTone::Neutral => Tone::Neutral,
        ViewTone::Accent => Tone::Accent,
        ViewTone::Success => Tone::Success,
        ViewTone::Warning => Tone::Warning,
        ViewTone::Danger => Tone::Danger,
        ViewTone::Info => Tone::Info,
    })
}

pub(crate) fn card_tone_to_view_tone(tone: Option<Tone>) -> Option<ViewTone> {
    tone.map(|tone| match tone {
        Tone::Neutral => ViewTone::Neutral,
        Tone::Accent => ViewTone::Accent,
        Tone::Success => ViewTone::Success,
        Tone::Warning => ViewTone::Warning,
        Tone::Danger => ViewTone::Danger,
        Tone::Info => ViewTone::Info,
    })
}

fn sanitize_tray_dispatch(dispatch: &ViewActionDispatch) -> Option<ViewActionDispatch> {
    match dispatch {
        ViewActionDispatch::Command { command, args } => {
            let clean = clean_id(command)?;
            Some(ViewActionDispatch::Command { command: clean, args: args.clone() })
        }
        ViewActionDispatch::Copy { text } => Some(ViewActionDispatch::Copy { text: text.clone() }),
        ViewActionDispatch::OpenUrl { url } if is_safe_http_url(url) => Some(ViewActionDispatch::OpenUrl { url: url.trim().to_string() }),
        _ => None,
    }
}

fn pick_tray_action(actions: Option<&[ViewAction]>, locale: &str) -> Option<ViewAction> {
    let actions = actions?;
    let mut usable: Vec<ViewAction> = actions
        .iter()
        .filter_map(|action| {
            let id = clean_id(&action.id)?;
            let dispatch = sanitize_tray_dispatch(&action.dispatch)?;
            let title = cut(&action.title.resolve(locale), MAX_LABEL);
            let title = if title.is_empty() { cut(&id, MAX_LABEL) } else { title };
            Some(ViewAction {
                id,
                title: ViewText::Plain(title),
                icon: None,
                tone: action.tone,
                primary: action.primary,
                destructive: action.destructive,
                shortcut: None,
                confirm: None,
                safety_level: None,
                dispatch,
            })
        })
        .collect();
    if let Some(pos) = usable.iter().position(|action| action.primary == Some(true)) {
        return Some(usable.swap_remove(pos));
    }
    usable.into_iter().next()
}

fn register_action(actions: &mut Vec<AllowedCardAction>, id: String, dispatch: ViewActionDispatch) {
    if !actions.iter().any(|existing| existing.id == id) {
        actions.push(AllowedCardAction { id, dispatch });
    }
}

fn unwrap_stack(mut block: &ViewBlock) -> &ViewBlock {
    for _ in 0..=MAX_STACK_DEPTH {
        match block {
            ViewBlock::Stack { children, .. } => match children.first() {
                Some(first) => block = first,
                None => break,
            },
            _ => break,
        }
    }
    block
}

fn fallback_metric(title: Option<String>, locale: &str, action: Option<ViewAction>, allowed: &mut Vec<AllowedCardAction>) -> (CardBody, ViewBlock) {
    let value = title.clone().unwrap_or_else(|| "View".to_string());
    let caption = if locale.starts_with("zh") {
        "在主面板中查看完整内容".to_string()
    } else {
        "Open the main panel for the full view".to_string()
    };
    let value_cut = cut(&value, MAX_VALUE);
    let kept_actions = action.map(|act| {
        register_action(allowed, act.id.clone(), act.dispatch.clone());
        vec![act]
    });
    let card = CardBody::Status { title: title.clone(), value: value_cut.clone(), caption: Some(caption.clone()), tone: Some(Tone::Neutral) };
    let block = ViewBlock::Metric {
        value: ViewText::Plain(value_cut),
        label: ViewText::Plain(title.unwrap_or_default()),
        caption: Some(ViewText::Plain(caption)),
        icon: None,
        tone: Some(ViewTone::Neutral),
        trend: None,
        progress: None,
        stale_after_ms: None,
        actions: kept_actions,
    };
    (card, block)
}

pub(crate) fn adapt_view_for_tray(doc: &ViewDocument, locale: &str) -> Result<(CardBody, ViewDocument, Vec<AllowedCardAction>), String> {
    doc.validate()?;
    let limits = SurfaceId::Tray.limits();
    let doc_title = optional_text(doc.title.as_ref(), locale, MAX_TITLE);
    let mut allowed: Vec<AllowedCardAction> = Vec::new();
    let root = unwrap_stack(&doc.block);

    let (card, adapted_block) = match root {
        ViewBlock::Metric { value, label, caption, tone, trend, progress, actions, .. } => {
            let resolved_value = cut(&value.resolve(locale), MAX_VALUE);
            if resolved_value.is_empty() {
                return Err("A metric tray card needs a non-empty value.".to_string());
            }
            let label_text = optional_text(Some(label), locale, MAX_TITLE);
            let title = doc_title.clone().or(label_text.clone());
            let caption_text = optional_text(caption.as_ref(), locale, MAX_CAPTION);
            let picked = pick_tray_action(actions.as_deref(), locale).or_else(|| pick_tray_action(doc.actions.as_deref(), locale));
            let kept_actions = picked.map(|act| {
                register_action(&mut allowed, act.id.clone(), act.dispatch.clone());
                vec![act]
            });
            let block = ViewBlock::Metric {
                value: ViewText::Plain(resolved_value.clone()),
                label: ViewText::Plain(label_text.or_else(|| title.clone()).unwrap_or_default()),
                caption: caption_text.clone().map(ViewText::Plain),
                icon: None,
                tone: *tone,
                trend: trend.clone(),
                progress: *progress,
                stale_after_ms: None,
                actions: kept_actions,
            };
            let card = CardBody::Status {
                title,
                value: resolved_value,
                caption: caption_text,
                tone: view_tone_to_card_tone(*tone),
            };
            (card, block)
        }
        ViewBlock::List { items, sections } => {
            let source = items
                .iter()
                .flatten()
                .chain(sections.iter().flatten().flat_map(|section| section.items.iter()));
            let mut card_items = Vec::new();
            let mut view_items = Vec::new();
            for raw in source {
                if view_items.len() >= limits.max_list_items {
                    break;
                }
                let Some(id) = clean_id(&raw.id) else { continue };
                let title_text = cut(&raw.title.resolve(locale), MAX_TITLE);
                if title_text.is_empty() || view_items.iter().any(|seen: &ViewListItem| seen.id == id) {
                    continue;
                }
                let subtitle_text = optional_text(raw.subtitle.as_ref(), locale, MAX_CAPTION);
                let picked = pick_tray_action(raw.actions.as_deref(), locale);
                let card_action = picked.as_ref().and_then(|act| match &act.dispatch {
                    ViewActionDispatch::Command { command, .. } => Some(CardAction { command: command.clone(), label: act.title.resolve(locale) }),
                    _ => None,
                });
                let view_actions = picked.map(|mut act| {
                    let unique_id = format!("item:{id}:{}", act.id);
                    act.id = unique_id.clone();
                    register_action(&mut allowed, unique_id, act.dispatch.clone());
                    vec![act]
                });
                card_items.push(CardItem { id: id.clone(), title: title_text.clone(), caption: subtitle_text.clone(), action: card_action });
                view_items.push(ViewListItem { id, title: ViewText::Plain(title_text), subtitle: subtitle_text.map(ViewText::Plain), icon: None, actions: view_actions });
            }
            let card = CardBody::List { title: doc_title.clone(), items: card_items };
            let block = ViewBlock::List { items: Some(view_items), sections: None };
            (card, block)
        }
        ViewBlock::Controls { items } => {
            let mut card_buttons = Vec::new();
            let mut view_controls = Vec::new();
            for raw in items {
                if view_controls.len() >= limits.max_controls {
                    break;
                }
                let ViewControl::Button { id, label, tone, action, .. } = raw else { continue };
                let Some(clean) = clean_id(id) else { continue };
                let label_text = cut(&label.resolve(locale), MAX_LABEL);
                if label_text.is_empty() {
                    continue;
                }
                if view_controls.iter().any(|seen| matches!(seen, ViewControl::Button { id: existing, .. } if existing == &clean)) {
                    continue;
                }
                let Some(dispatch) = sanitize_tray_dispatch(&action.dispatch) else { continue };
                let unique_id = format!("ctrl:{clean}");
                register_action(&mut allowed, unique_id.clone(), dispatch.clone());
                if let ViewActionDispatch::Command { command, .. } = &dispatch {
                    card_buttons.push(CardButton { id: clean.clone(), label: label_text.clone(), command: command.clone() });
                }
                view_controls.push(ViewControl::Button {
                    id: clean,
                    label: ViewText::Plain(label_text.clone()),
                    icon: None,
                    tone: *tone,
                    action: ViewAction {
                        id: unique_id,
                        title: ViewText::Plain(label_text),
                        icon: None,
                        tone: action.tone,
                        primary: action.primary,
                        destructive: action.destructive,
                        shortcut: None,
                        confirm: None,
                        safety_level: None,
                        dispatch,
                    },
                });
            }
            if view_controls.is_empty() {
                let picked = pick_tray_action(doc.actions.as_deref(), locale);
                fallback_metric(doc_title.clone(), locale, picked, &mut allowed)
            } else {
                let card = if card_buttons.is_empty() {
                    CardBody::Status {
                        title: doc_title.clone(),
                        value: doc_title.clone().unwrap_or_else(|| "Controls".to_string()),
                        caption: None,
                        tone: Some(Tone::Neutral),
                    }
                } else {
                    CardBody::Controls { title: doc_title.clone(), controls: card_buttons }
                };
                let block = ViewBlock::Controls { items: view_controls };
                (card, block)
            }
        }
        ViewBlock::Detail { actions, .. } | ViewBlock::Form { actions, .. } => {
            let picked = pick_tray_action(actions.as_deref(), locale).or_else(|| pick_tray_action(doc.actions.as_deref(), locale));
            fallback_metric(doc_title.clone(), locale, picked, &mut allowed)
        }
        ViewBlock::Grid { .. } | ViewBlock::Stack { direction: StackDirection::Vertical | StackDirection::Horizontal, .. } | ViewBlock::Unknown => {
            let picked = pick_tray_action(doc.actions.as_deref(), locale);
            fallback_metric(doc_title.clone(), locale, picked, &mut allowed)
        }
    };

    let adapted_doc = ViewDocument {
        protocol: VIEW_PROTOCOL_VERSION.to_string(),
        id: doc.id.clone(),
        title: doc_title.map(ViewText::Plain),
        subtitle: None,
        stale_after_ms: None,
        safety_level: None,
        block: adapted_block,
        timeline: None,
        actions: None,
    };
    Ok((card, adapted_doc, allowed))
}

pub(crate) fn legacy_card_to_view(name: &str, body: &CardBody) -> (ViewDocument, Vec<AllowedCardAction>) {
    let mut allowed = Vec::new();
    let (title, block) = match body {
        CardBody::Status { title, value, caption, tone } => (
            title.clone(),
            ViewBlock::Metric {
                value: ViewText::Plain(value.clone()),
                label: ViewText::Plain(title.clone().unwrap_or_else(|| name.to_string())),
                caption: caption.clone().map(ViewText::Plain),
                icon: None,
                tone: card_tone_to_view_tone(*tone),
                trend: None,
                progress: None,
                stale_after_ms: None,
                actions: None,
            },
        ),
        CardBody::List { title, items } => {
            let view_items = items
                .iter()
                .map(|item| {
                    let actions = item.action.as_ref().map(|action| {
                        let id = format!("item:{}:{}", item.id, action.command);
                        let dispatch = ViewActionDispatch::Command { command: action.command.clone(), args: None };
                        register_action(&mut allowed, id.clone(), dispatch.clone());
                        vec![ViewAction {
                            id,
                            title: ViewText::Plain(action.label.clone()),
                            icon: None,
                            tone: None,
                            primary: Some(true),
                            destructive: None,
                            shortcut: None,
                            confirm: None,
                            safety_level: None,
                            dispatch,
                        }]
                    });
                    ViewListItem {
                        id: item.id.clone(),
                        title: ViewText::Plain(item.title.clone()),
                        subtitle: item.caption.clone().map(ViewText::Plain),
                        icon: None,
                        actions,
                    }
                })
                .collect();
            (title.clone(), ViewBlock::List { items: Some(view_items), sections: None })
        }
        CardBody::Controls { title, controls } => {
            let view_controls = controls
                .iter()
                .map(|control| {
                    let id = format!("ctrl:{}", control.id);
                    let dispatch = ViewActionDispatch::Command { command: control.command.clone(), args: None };
                    register_action(&mut allowed, id.clone(), dispatch.clone());
                    ViewControl::Button {
                        id: control.id.clone(),
                        label: ViewText::Plain(control.label.clone()),
                        icon: None,
                        tone: None,
                        action: ViewAction {
                            id,
                            title: ViewText::Plain(control.label.clone()),
                            icon: None,
                            tone: None,
                            primary: None,
                            destructive: None,
                            shortcut: None,
                            confirm: None,
                            safety_level: None,
                            dispatch,
                        },
                    }
                })
                .collect();
            (title.clone(), ViewBlock::Controls { items: view_controls })
        }
    };
    let doc = ViewDocument {
        protocol: VIEW_PROTOCOL_VERSION.to_string(),
        id: None,
        title: title.map(ViewText::Plain),
        subtitle: None,
        stale_after_ms: None,
        safety_level: None,
        block,
        timeline: None,
        actions: None,
    };
    (doc, allowed)
}

use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::plugin_kernel::view_ir::{ViewActionDispatch, ViewDocument};

use super::card_view::{adapt_view_for_tray, legacy_card_to_view, AllowedCardAction};

pub(crate) const MAX_CARDS: usize = 4;
const MAX_ITEMS: usize = 5;
const MAX_BUTTONS: usize = 4;
pub(crate) const MAX_TITLE: usize = 60;
pub(crate) const MAX_VALUE: usize = 40;
pub(crate) const MAX_CAPTION: usize = 100;
pub(crate) const MAX_LABEL: usize = 24;
pub(crate) const MAX_ID: usize = 64;
const SEPARATOR: char = '\n';

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CardAction {
    pub(crate) command: String,
    pub(crate) label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CardItem {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) caption: Option<String>,
    pub(crate) action: Option<CardAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CardButton {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(crate) enum CardBody {
    Status { title: Option<String>, value: String, caption: Option<String>, tone: Option<Tone> },
    List { title: Option<String>, items: Vec<CardItem> },
    Controls { title: Option<String>, controls: Vec<CardButton> },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayPluginCard {
    pub(crate) plugin: String,
    pub(crate) name: String,
    pub(crate) card: CardBody,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) view: Option<ViewDocument>,
}

#[derive(Debug, Clone, PartialEq)]
struct StoredCard {
    public: TrayPluginCard,
    actions: Vec<AllowedCardAction>,
}

static CARDS: Mutex<Vec<StoredCard>> = Mutex::new(Vec::new());

fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

fn optional(text: Option<String>, max: usize) -> Option<String> {
    text.map(|text| cut(&text, max)).filter(|text| !text.is_empty())
}

fn identified(id: &str) -> Option<String> {
    let id = id.trim();
    (!id.is_empty() && id.chars().count() <= MAX_ID && !id.contains(SEPARATOR)).then(|| id.to_string())
}

fn action(action: Option<CardAction>) -> Option<CardAction> {
    let action = action?;
    let command = identified(&action.command)?;
    let label = cut(&action.label, MAX_LABEL);
    (!label.is_empty()).then_some(CardAction { command, label })
}

pub(crate) fn tidy(body: CardBody) -> Result<CardBody, String> {
    match body {
        CardBody::Status { title, value, caption, tone } => {
            let value = cut(&value, MAX_VALUE);
            if value.is_empty() {
                return Err("A status card needs a value.".to_string());
            }
            Ok(CardBody::Status { title: optional(title, MAX_TITLE), value, caption: optional(caption, MAX_CAPTION), tone })
        }
        CardBody::List { title, items } => {
            let mut kept: Vec<CardItem> = Vec::new();
            for item in items {
                if kept.len() == MAX_ITEMS {
                    break;
                }
                let (Some(id), title_text) = (identified(&item.id), cut(&item.title, MAX_TITLE)) else { continue };
                if title_text.is_empty() || kept.iter().any(|seen| seen.id == id) {
                    continue;
                }
                kept.push(CardItem { id, title: title_text, caption: optional(item.caption, MAX_CAPTION), action: action(item.action) });
            }
            Ok(CardBody::List { title: optional(title, MAX_TITLE), items: kept })
        }
        CardBody::Controls { title, controls } => {
            let mut kept: Vec<CardButton> = Vec::new();
            for control in controls {
                if kept.len() == MAX_BUTTONS {
                    break;
                }
                let (Some(id), Some(command)) = (identified(&control.id), identified(&control.command)) else { continue };
                let label = cut(&control.label, MAX_LABEL);
                if label.is_empty() || kept.iter().any(|seen| seen.id == id) {
                    continue;
                }
                kept.push(CardButton { id, label, command });
            }
            if kept.is_empty() {
                return Err("A controls card needs at least one button with an id, a label and a command.".to_string());
            }
            Ok(CardBody::Controls { title: optional(title, MAX_TITLE), controls: kept })
        }
    }
}

pub(crate) fn command_id(plugin: &str, command: &str) -> String {
    format!("{plugin}{SEPARATOR}{command}")
}

fn commands_of(card: &TrayPluginCard) -> Vec<String> {
    match &card.card {
        CardBody::Status { .. } => Vec::new(),
        CardBody::List { items, .. } => items.iter().filter_map(|item| item.action.as_ref()).map(|action| command_id(&card.plugin, &action.command)).collect(),
        CardBody::Controls { controls, .. } => controls.iter().map(|control| command_id(&card.plugin, &control.command)).collect(),
    }
}

pub(super) fn listed() -> Vec<TrayPluginCard> {
    CARDS.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|entry| entry.public.clone()).collect()
}

pub(super) fn knows(id: &str) -> bool {
    CARDS.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|entry| {
        commands_of(&entry.public).iter().any(|command| command == id)
            || entry.actions.iter().any(|action| match &action.dispatch {
                ViewActionDispatch::Command { command, .. } => command_id(&entry.public.plugin, command) == id,
                _ => false,
            })
    })
}

pub(super) fn resolve_action(plugin: &str, action_id: &str) -> Option<ViewActionDispatch> {
    CARDS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|entry| entry.public.plugin == plugin)
        .and_then(|entry| entry.actions.iter().find(|action| action.id == action_id))
        .map(|action| action.dispatch.clone())
}

fn upsert(entry: StoredCard) -> Result<bool, String> {
    let mut cards = CARDS.lock().unwrap_or_else(PoisonError::into_inner);
    match cards.iter().position(|seen| seen.public.plugin == entry.public.plugin) {
        Some(at) if cards[at] == entry => Ok(false),
        Some(at) => {
            cards[at] = entry;
            Ok(true)
        }
        None if cards.len() >= MAX_CARDS => Err(format!("The tray card has room for {MAX_CARDS} plugin cards.")),
        None => {
            cards.push(entry);
            Ok(true)
        }
    }
}

pub(crate) fn set(plugin: &str, name: &str, body: CardBody) -> Result<bool, String> {
    let clean_name = cut(name, MAX_TITLE);
    let clean_body = tidy(body)?;
    let (view, actions) = legacy_card_to_view(&clean_name, &clean_body);
    upsert(StoredCard { public: TrayPluginCard { plugin: plugin.to_string(), name: clean_name, card: clean_body, view: Some(view) }, actions })
}

pub(crate) fn set_view(plugin: &str, name: &str, doc: ViewDocument, locale: &str) -> Result<bool, String> {
    let clean_name = cut(name, MAX_TITLE);
    let (card, view, actions) = adapt_view_for_tray(&doc, locale)?;
    upsert(StoredCard { public: TrayPluginCard { plugin: plugin.to_string(), name: clean_name, card, view: Some(view) }, actions })
}

pub(crate) fn clear(plugin: Option<&str>) -> bool {
    let mut cards = CARDS.lock().unwrap_or_else(PoisonError::into_inner);
    let before = cards.len();
    cards.retain(|entry| plugin.is_some_and(|plugin| entry.public.plugin != plugin));
    cards.len() != before
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;

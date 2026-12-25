use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::launch::Request;
use crate::run::{Control, Shown, Stopped};
use crate::gate::Why;
use crate::map::{Map, Set};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Asking {
    pub request: Request,
    pub ticket: u64,
    pub why: Option<Why>,
    pub print: String,
    pub text: String,
    pub params: Map<String, Value>,
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Draft {
    pub id: Option<String>,
    pub arrived: bool,
    pub text: String,
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Arriving {
    pub text: String,
    pub action: Option<String>,
    pub problems: Vec<String>,
}

const MOST_SCREEN: usize = 96 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub enum Screen {
    #[default]
    List,
    Detail(String),
    Ask(Box<Asking>),
    Edit(Draft),
    Import(Arriving),
}

impl Screen {
    pub fn too_big_to_keep(&self) -> bool {
        let size = match self {
            Screen::Ask(asking) => {
                asking.text.len()
                    + asking.request.text.as_ref().map_or(0, String::len)
                    + asking
                        .params
                        .values()
                        .map(|value| value.to_string().len())
                        .sum::<usize>()
            }
            Screen::Edit(draft) => draft.text.len(),
            Screen::Import(arriving) => arriving.text.len(),
            Screen::List | Screen::Detail(_) => 0,
        };
        size > MOST_SCREEN
    }
}

pub struct Running {
    pub request: Request,
    pub title: String,
    pub control: Arc<Control>,
    pub step: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub action: String,
    pub title: String,
    pub shown: Vec<Shown>,
    pub ai_local: Option<bool>,
    pub stopped: Option<Stopped>,
}

#[derive(Default)]
pub struct Live {
    pub runs: Map<u64, Running>,
    pub next: u64,
    pub card: Option<Card>,
    pub note: Option<String>,
    pub hotkeys: Map<String, String>,
    pub refused_keys: Set<String>,
    pub armed: Option<i64>,
    pub indexed: Option<String>,
    pub secret_drafts: Map<String, String>,
    pub schedule_kind: String,
    pub schedule_page: usize,
    pub schedule_value: String,
}

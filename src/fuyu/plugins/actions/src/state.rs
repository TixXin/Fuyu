use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::launch::Request;
use crate::run::{Control, Shown, Stopped};
use crate::gate::Why;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Asking {
    pub request: Request,
    pub ticket: u64,
    pub why: Option<Why>,
    pub print: String,
    pub text: String,
    pub params: BTreeMap<String, Value>,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub enum Screen {
    #[default]
    List,
    Detail(String),
    Ask(Box<Asking>),
    Edit(Draft),
    Import(Arriving),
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
    pub runs: BTreeMap<u64, Running>,
    pub next: u64,
    pub card: Option<Card>,
    pub note: Option<String>,
    pub hotkeys: BTreeMap<String, String>,
    pub refused_keys: BTreeSet<String>,
    pub armed: Option<i64>,
    pub indexed: Option<String>,
    pub secret_drafts: BTreeMap<String, String>,
    pub schedule_kind: String,
    pub schedule_value: String,
}

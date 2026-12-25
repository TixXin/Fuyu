use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use serde_json::{Map, Value, json};

use super::{Outcome, check_id, check_state, put, read_button, read_progress, remove, wait};
use crate::local_api::{LocalApi, Needs};

pub const USAGE: &str = "fuyu activity: put ongoing work on the Fuyu island with progress and buttons

Usage:
  fuyu activity start <id> --title <text> [fields] [--wait-button [--timeout <seconds>]]
  fuyu activity update <id> [fields]
  fuyu activity end <id> [--failed] [--title <text>] [--body <text>] [--remove]
  fuyu activity wait <id> [--timeout <seconds>]
  fuyu activity list

Fields:
  --title <text>          Up to 120 characters
  --body <text>           Shown on hover; \"\" clears it
  --progress <0..1|N%>    e.g. 0.6 or 60%
  --state <state>         running, waiting, success or failed
  --icon <name>           download, upload, build, test, deploy, sync, terminal or bell
  --name <text>           Name shown on the island (default: the source)
  --source <name>         Lowercase source id (default: cli)
  --button <id=Label>     Up to 3; --no-buttons clears them
  --config <path>         local-api.json to use

start --wait-button waits until a button is pressed and prints its id.
wait and --wait-button exit 0 when a button was pressed, 3 when the
activity ended, 4 on --timeout. Turn on \"Allow live activities\" in
Fuyu > Settings > Local API first.";

const BY_HAND: &str = "cli";
const ENDED: u8 = 3;
const TIMED_OUT: u8 = 4;

#[derive(Debug, Clone, PartialEq)]
pub enum Deed {
    Put { id: String, fields: Map<String, Value>, wait: Option<Option<u64>> },
    Remove { id: String },
    Wait { id: String, seconds: Option<u64> },
    List,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub settings: Option<PathBuf>,
    pub deed: Deed,
}

#[derive(Default)]
struct Given {
    fields: Map<String, Value>,
    settings: Option<PathBuf>,
    wait: bool,
    seconds: Option<u64>,
    remove: bool,
    failed: bool,
}

fn or_clear(text: &str) -> Value {
    if text.trim().is_empty() { Value::Null } else { json!(text) }
}

fn seconds(text: &str) -> Result<u64, String> {
    text.parse().ok().filter(|seconds| *seconds > 0).ok_or_else(|| format!("--timeout \"{text}\" must be a whole number of seconds"))
}

fn only(options: &str, action: &str, allowed: bool) -> Result<(), String> {
    if allowed { Ok(()) } else { Err(format!("{options} does not go with activity {action}")) }
}

impl Given {
    fn read(action: &str, args: &[String]) -> Result<Self, String> {
        let mut given = Self::default();
        let mut buttons: Option<Vec<Value>> = None;
        let mut args = args.iter();
        while let Some(option) = args.next() {
            let mut value = || args.next().map(String::as_str).ok_or_else(|| format!("{option} needs a value"));
            let (name, field) = match option.as_str() {
                "--title" => ("title", json!(value()?)),
                "--source" => ("source", json!(value()?)),
                "--body" => ("body", or_clear(value()?)),
                "--name" => ("name", or_clear(value()?)),
                "--icon" => ("icon", or_clear(value()?)),
                "--progress" => ("progress", json!(read_progress(value()?)?)),
                "--state" => {
                    let state = value()?;
                    check_state(state)?;
                    ("state", json!(state))
                }
                other => {
                    match other {
                        "--config" => given.settings = Some(PathBuf::from(value()?)),
                        "--button" => buttons.get_or_insert_default().push(read_button(value()?)?),
                        "--no-buttons" => buttons = Some(Vec::new()),
                        "--wait-button" => given.wait = true,
                        "--timeout" => given.seconds = Some(seconds(value()?)?),
                        "--remove" => given.remove = true,
                        "--failed" => given.failed = true,
                        _ => return Err(format!("unknown option {other} for activity {action}")),
                    }
                    continue;
                }
            };
            given.fields.insert(name.to_owned(), field);
        }
        if let Some(buttons) = buttons {
            given.fields.insert("buttons".to_owned(), Value::Array(buttons));
        }
        Ok(given)
    }

    fn text(&self, field: &str) -> Option<&str> {
        self.fields.get(field).and_then(Value::as_str)
    }

    fn end(mut self, id: String) -> Result<Deed, String> {
        let state = if self.failed { "failed" } else { self.text("state").unwrap_or("success") }.to_owned();
        if !matches!(state.as_str(), "success" | "failed") {
            return Err("activity end takes --failed or --state success|failed".to_owned());
        }
        if state == "success" {
            self.fields.entry("progress").or_insert(json!(1));
        }
        self.fields.insert("state".to_owned(), json!(state));
        self.fields.entry("buttons").or_insert_with(|| json!([]));
        Ok(Deed::Put { id, fields: self.fields, wait: None })
    }

    fn start(&mut self) -> Result<(), String> {
        if self.text("title").is_none_or(|title| title.trim().is_empty()) {
            return Err("activity start needs --title".to_owned());
        }
        self.fields.entry("source").or_insert(json!(BY_HAND));
        let has_buttons = self.fields.get("buttons").and_then(Value::as_array).is_some_and(|buttons| !buttons.is_empty());
        if self.wait && !has_buttons {
            return Err("--wait-button needs at least one --button id=Label".to_owned());
        }
        Ok(())
    }

    fn deed(mut self, action: &str, id: String) -> Result<Deed, String> {
        let bare = self.fields.is_empty() && !self.wait && !self.failed;
        match action {
            "list" => {
                only("options", action, bare && !self.remove && self.seconds.is_none())?;
                Ok(Deed::List)
            }
            "wait" => {
                only("this option", action, bare && !self.remove)?;
                Ok(Deed::Wait { id, seconds: self.seconds })
            }
            "end" if self.remove => {
                only("--remove with other options", action, bare && self.seconds.is_none())?;
                Ok(Deed::Remove { id })
            }
            "end" => {
                only("--wait-button or --timeout", action, !self.wait && self.seconds.is_none())?;
                self.end(id)
            }
            _ => {
                only("--remove or --failed", action, !self.remove && !self.failed)?;
                only("--timeout without --wait-button", action, self.wait || self.seconds.is_none())?;
                if action == "start" {
                    self.start()?;
                } else if self.wait {
                    return Err("--wait-button goes with activity start; use fuyu activity wait".to_owned());
                }
                Ok(Deed::Put { id, wait: self.wait.then_some(self.seconds), fields: self.fields })
            }
        }
    }
}

impl Order {
    pub fn read(args: &[String]) -> Result<Self, String> {
        let (action, rest) = args.split_first().ok_or("which activity command? start, update, end, wait or list")?;
        let (id, rest) = match action.as_str() {
            "list" => (String::new(), rest),
            "start" | "update" | "end" | "wait" => {
                let (id, rest) = rest.split_first().ok_or_else(|| format!("activity {action} needs an id"))?;
                check_id(id)?;
                (id.clone(), rest)
            }
            other => return Err(format!("unknown activity command {other}")),
        };
        let mut given = Given::read(action, rest)?;
        Ok(Self { settings: given.settings.take(), deed: given.deed(action, id)? })
    }

    pub fn carry_out(self) -> ExitCode {
        let api = LocalApi::new(self.settings);
        self.deed.carry_out(&api).unwrap_or_else(|error| {
            eprintln!("{error}");
            ExitCode::FAILURE
        })
    }
}

impl Deed {
    fn carry_out(self, api: &LocalApi) -> Result<ExitCode, String> {
        let within = |seconds: Option<u64>| seconds.map(Duration::from_secs);
        match self {
            Self::List => {
                let data = api.call("GET", "/v1/activities", None, Needs::Activities)?;
                println!("{data:#}");
            }
            Self::Remove { id } => drop(remove(api, &id)?),
            Self::Wait { id, seconds } => return wait(api, &id, within(seconds)).map(told),
            Self::Put { id, fields, wait: asked } => {
                put(api, &id, fields)?;
                if let Some(seconds) = asked {
                    return wait(api, &id, within(seconds)).map(told);
                }
            }
        }
        Ok(ExitCode::SUCCESS)
    }
}

fn told(outcome: Outcome) -> ExitCode {
    match outcome {
        Outcome::Pressed(button) => {
            println!("{button}");
            ExitCode::SUCCESS
        }
        Outcome::Ended(state) => {
            let state = if state.is_empty() { state } else { format!(" ({state})") };
            eprintln!("The activity ended{state} before a button was pressed.");
            ExitCode::from(ENDED)
        }
        Outcome::TimedOut(_) => {
            eprintln!("No button was pressed in time.");
            ExitCode::from(TIMED_OUT)
        }
    }
}

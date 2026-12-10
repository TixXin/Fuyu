use crate::activity::{self, Outcome};
use crate::api::Client;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::time::Duration;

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

const DEFAULT_SOURCE: &str = "cli";
pub const EXIT_ENDED: i32 = 3;
pub const EXIT_TIMEOUT: i32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    Put { id: String, body: Map<String, Value>, wait: Option<Option<u64>> },
    Remove { id: String },
    Wait { id: String, timeout: Option<u64> },
    List,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub config: Option<PathBuf>,
    pub run: Run,
}

struct Flags<'a> {
    rest: std::slice::Iter<'a, String>,
}

impl<'a> Flags<'a> {
    fn value(&mut self, flag: &str) -> Result<&'a str, String> {
        self.rest.next().map(String::as_str).ok_or_else(|| format!("{flag} needs a value"))
    }
}

fn clearable(text: &str) -> Value {
    if text.trim().is_empty() {
        Value::Null
    } else {
        json!(text)
    }
}

fn seconds(text: &str) -> Result<u64, String> {
    text.parse::<u64>().ok().filter(|value| *value > 0).ok_or_else(|| format!("--timeout \"{text}\" must be a whole number of seconds"))
}

pub fn parse(args: &[String]) -> Result<Invocation, String> {
    let Some((action, rest)) = args.split_first() else { return Err("which activity command? start, update, end, wait or list".into()) };
    let (id, rest) = match action.as_str() {
        "list" => (None, rest),
        "start" | "update" | "end" | "wait" => {
            let (id, rest) = rest.split_first().ok_or_else(|| format!("activity {action} needs an id"))?;
            activity::check_id(id)?;
            (Some(id.clone()), rest)
        }
        other => return Err(format!("unknown activity command {other}")),
    };
    let mut body = Map::new();
    let mut buttons: Option<Vec<Value>> = None;
    let (mut config, mut wait, mut timeout, mut remove, mut failed) = (None, false, None, false, false);
    let mut flags = Flags { rest: rest.iter() };
    while let Some(flag) = flags.rest.next() {
        let flag = flag.as_str();
        match flag {
            "--config" => config = Some(PathBuf::from(flags.value(flag)?)),
            "--title" => {
                body.insert("title".into(), json!(flags.value(flag)?));
            }
            "--body" | "--name" => {
                body.insert(flag.trim_start_matches("--").into(), clearable(flags.value(flag)?));
            }
            "--source" => {
                body.insert("source".into(), json!(flags.value(flag)?));
            }
            "--icon" => {
                body.insert("icon".into(), clearable(flags.value(flag)?));
            }
            "--progress" => {
                body.insert("progress".into(), json!(activity::parse_progress(flags.value(flag)?)?));
            }
            "--state" => {
                let state = flags.value(flag)?;
                activity::check_state(state)?;
                body.insert("state".into(), json!(state));
            }
            "--button" => buttons.get_or_insert_with(Vec::new).push(activity::parse_button(flags.value(flag)?)?),
            "--no-buttons" => buttons = Some(Vec::new()),
            "--wait-button" => wait = true,
            "--timeout" => timeout = Some(seconds(flags.value(flag)?)?),
            "--remove" => remove = true,
            "--failed" => failed = true,
            other => return Err(format!("unknown option {other} for activity {action}")),
        }
    }
    if let Some(buttons) = buttons {
        body.insert("buttons".into(), Value::Array(buttons));
    }
    let id = id.unwrap_or_default();
    let refuse = |flag: &str, allowed: bool| if allowed { Ok(()) } else { Err(format!("{flag} does not go with activity {action}")) };
    match action.as_str() {
        "list" => {
            refuse("options", body.is_empty() && !wait && !remove && !failed && timeout.is_none())?;
            Ok(Invocation { config, run: Run::List })
        }
        "wait" => {
            refuse("this option", body.is_empty() && !wait && !remove && !failed)?;
            Ok(Invocation { config, run: Run::Wait { id, timeout } })
        }
        "end" if remove => {
            refuse("--remove with other options", body.is_empty() && !wait && !failed && timeout.is_none())?;
            Ok(Invocation { config, run: Run::Remove { id } })
        }
        "end" => {
            refuse("--wait-button or --timeout", !wait && timeout.is_none())?;
            let state = if failed { "failed" } else { body.get("state").and_then(Value::as_str).unwrap_or("success") }.to_string();
            if !matches!(state.as_str(), "success" | "failed") {
                return Err("activity end takes --failed or --state success|failed".into());
            }
            body.insert("state".into(), json!(state));
            if state == "success" && !body.contains_key("progress") {
                body.insert("progress".into(), json!(1));
            }
            body.entry("buttons").or_insert_with(|| json!([]));
            Ok(Invocation { config, run: Run::Put { id, body, wait: None } })
        }
        _ => {
            refuse("--remove or --failed", !remove && !failed)?;
            refuse("--timeout without --wait-button", wait || timeout.is_none())?;
            if action == "update" && wait {
                return Err("--wait-button goes with activity start; use fuyu activity wait".into());
            }
            if action == "start" {
                if !body.get("title").and_then(Value::as_str).is_some_and(|title| !title.trim().is_empty()) {
                    return Err("activity start needs --title".into());
                }
                body.entry("source").or_insert_with(|| json!(DEFAULT_SOURCE));
                if wait && body.get("buttons").and_then(Value::as_array).is_none_or(Vec::is_empty) {
                    return Err("--wait-button needs at least one --button id=Label".into());
                }
            }
            Ok(Invocation { config, run: Run::Put { id, body, wait: wait.then_some(timeout) } })
        }
    }
}

fn report(outcome: Outcome) -> i32 {
    match outcome {
        Outcome::Pressed(button) => {
            println!("{button}");
            0
        }
        Outcome::Ended(state) => {
            eprintln!("The activity ended{} before a button was pressed.", if state.is_empty() { String::new() } else { format!(" ({state})") });
            EXIT_ENDED
        }
        Outcome::TimedOut(_) => {
            eprintln!("No button was pressed in time.");
            EXIT_TIMEOUT
        }
    }
}

pub fn run(client: &Client, run: Run) -> i32 {
    let result = match run {
        Run::List => client.call("GET", "/v1/activities", None, crate::api::Needs::Activities).map(|data| {
            println!("{}", serde_json::to_string_pretty(&data).unwrap_or_default());
            0
        }),
        Run::Remove { id } => activity::remove(client, &id).map(|_| 0),
        Run::Wait { id, timeout } => activity::wait(client, &id, timeout.map(Duration::from_secs)).map(report),
        Run::Put { id, body, wait } => activity::put(client, &id, &body).and_then(|_| match wait {
            Some(timeout) => activity::wait(client, &id, timeout.map(Duration::from_secs)).map(report),
            None => Ok(0),
        }),
    };
    result.unwrap_or_else(|error| {
        eprintln!("{error}");
        1
    })
}

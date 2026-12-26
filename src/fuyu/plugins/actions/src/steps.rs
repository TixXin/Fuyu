use std::sync::Arc;

use fuyu_contracts_ai::ai::Which as AiWhich;
use fuyu_contracts_ai::translator::{Piece, Rewrite, Task};
use fuyu_contracts_planner::notes::Write as NoteWrite;
use fuyu_contracts_planner::todos::Add;
use fuyu_contracts_plugins::commands::Run as CommandRun;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_data::fs::{Kind, State, Stat};
use fuyu_system_input::clipboard::{Content, Write as ClipboardWrite};
use fuyu_system_input::paste::{Paste, Pasted};
use fuyu_system_integration::shell::Open;
use fuyu_system_machine::process::{Run as ProgramRun, Which};
use fuyu_system_machine::secrets::Get;
use fuyu_system_net::net::{Chunk, Part, Request};
use serde_json::Value;

use crate::json::Json;
use crate::run::{Job, Shown};
use crate::template::{Ref, Values, render, render_value};
use crate::transform::{MOST_OUTPUT, StepError, encode_component, js_trim, pick, read_json, regex_matches, too_large, transform};
use crate::url;
use crate::services::{Ai, Clipboard, Commands, Fs, Net, Notes, Pasting, Process, Secrets, ShellIntegration, Timer, Todos, Translator};

const MOST_REDIRECTS: usize = 5;
const HTTP_MS: u64 = 10_000;
const RUN_MS: u64 = 15_000;
const AI_MS: u64 = 60_000;
const COMMAND_MS: u64 = 30_000;
const OTHER_MS: u64 = 10_000;

pub struct Host {
    pub net: Arc<dyn Net>,
    pub process: Arc<dyn Process>,
    pub secrets: Arc<dyn Secrets>,
    pub clipboard: Arc<dyn Clipboard>,
    pub paste: Arc<dyn Pasting>,
    pub open: Arc<dyn ShellIntegration>,
    pub translator: Arc<dyn Translator>,
    pub ai: Arc<dyn Ai>,
    pub todos: Arc<dyn Todos>,
    pub notes: Arc<dyn Notes>,
    pub commands: Arc<dyn Commands>,
    pub timer: Arc<dyn Timer>,
    pub files: Arc<dyn Fs>,
}

#[derive(Debug, Default)]
pub struct Made {
    pub output: Option<Json>,
    pub shown: Option<Shown>,
    pub ai_local: Option<bool>,
}

fn output(value: Json) -> Made {
    Made { output: Some(value), ..Made::default() }
}

fn text_of<'a>(step: &'a Value, key: &str) -> &'a str {
    step.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub fn patience(step: &Value, kind: &str) -> u64 {
    let own = step.get("timeoutMs").and_then(Value::as_u64);
    match kind {
        "http" => own.unwrap_or(HTTP_MS) + 1000,
        "run" => own.unwrap_or(RUN_MS) + 1000,
        "ai" => AI_MS,
        "command" => COMMAND_MS,
        _ => OTHER_MS,
    }
}

fn unfit(error: String) -> StepError {
    if error == "too-large" { too_large() } else { StepError::new("bad-template", error) }
}

fn filled(text: &str, values: &Values) -> Result<String, StepError> {
    render(text, values, MOST_OUTPUT).map_err(unfit)
}

fn field(step: &Value, key: &str, values: &Values) -> Result<String, StepError> {
    filled(text_of(step, key), values)
}

fn failed(failure: Failure) -> StepError {
    let code = match failure.code.as_str() {
        "not-found" => "not-found",
        "timeout" => "timeout",
        "canceled" => "canceled",
        "too-large" => "too-large",
        Failure::NOT_READY => "plugin-missing",
        _ => "unavailable",
    };
    StepError::new(code, failure.message)
}

fn nothing(what: &str) -> StepError {
    StepError::new("empty", what.to_owned())
}

fn resolve(name: &str, values: &Values) -> Json {
    match name {
        "input" => values.input.clone(),
        "prev" => values.prev.clone().unwrap_or_default(),
        other => other.strip_prefix("steps.").and_then(|id| values.steps.get(id).cloned()).unwrap_or_default(),
    }
}

pub fn holds(when: Option<&Value>, values: &Values, input_kind: &str) -> Result<bool, StepError> {
    let Some(when) = when else { return Ok(false) };
    let from = when.get("from").and_then(Value::as_str).unwrap_or(if values.prev.is_some() { "prev" } else { "input" });
    let target = resolve(from, values);
    let text = target.text();
    let kind = match (&target, from) {
        (_, "input") if !matches!(input_kind, "text" | "none") => input_kind,
        (Json::Obj(_) | Json::Arr(_), _) => "json",
        _ => "text/plain",
    };
    if let Some(part) = when.get("contains").and_then(Value::as_str)
        && !text.contains(&filled(part, values)?)
    {
        return Ok(false);
    }
    if let Some(expected) = when.get("equals") {
        let same = match expected {
            Value::String(expected) => text == filled(expected, values)?,
            Value::Bool(expected) => target == Json::Bool(*expected),
            Value::Number(expected) => target == Json::Num(expected.as_f64().unwrap_or_default()),
            Value::Null => target == Json::Null,
            _ => false,
        };
        if !same {
            return Ok(false);
        }
    }
    if let Some(pattern) = when.get("matches").and_then(Value::as_str)
        && !regex_matches(pattern, &text)
    {
        return Ok(false);
    }
    if let Some(wanted) = when.get("kind").and_then(Value::as_str)
        && wanted != kind
        && !(kind == "json" && wanted.starts_with("json/"))
    {
        return Ok(false);
    }
    if let Some(wanted) = when.get("exists").and_then(Value::as_bool)
        && (target != Json::Null) != wanted
    {
        return Ok(false);
    }
    if let Some(wanted) = when.get("notEmpty").and_then(Value::as_bool)
        && js_trim(&text).is_empty() == wanted
    {
        return Ok(false);
    }
    Ok(true)
}

fn changed(job: &Job, step: &Value, values: &Values) -> Result<Made, StepError> {
    let out = transform(step, &field(step, "text", values)?, &field(step, "replacement", values)?, job.offset_min)?;
    Ok(output(Json::Str(out)))
}

fn show(job: &Job, step: &Value, values: &Values) -> Result<Made, StepError> {
    let text = match step.get("text") {
        Some(Value::Object(entries)) => entries.get(if job.zh { "zh-CN" } else { "en" }).and_then(Value::as_str).unwrap_or_default(),
        _ => text_of(step, "text"),
    };
    let actions = step.get("actions").and_then(Value::as_array).map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default();
    Ok(Made { shown: Some(Shown { text: filled(text, values)?, actions }), ..Made::default() })
}

pub async fn copy(clipboard: &dyn Clipboard, text: String) -> Result<(), StepError> {
    clipboard.write(Caller::default(), ClipboardWrite { content: Content::text(text), unrecorded: false }).await.map_err(failed)
}

pub const NOT_PASTED: [&str; 3] = ["paste-elevated", "paste-unpermitted", "paste-no-target"];

pub async fn type_into(clipboard: &dyn Clipboard, pasting: &dyn Pasting, text: String, enter: bool) -> Result<(), StepError> {
    copy(clipboard, text).await?;
    let copied_only = |code: &str| Err(StepError::new(code, "the text is only on the clipboard"));
    match pasting.paste(Caller::default(), Paste { enter }).await.map_err(failed)? {
        Pasted::Sent => Ok(()),
        Pasted::Elevated => copied_only(NOT_PASTED[0]),
        Pasted::Unpermitted => copied_only(NOT_PASTED[1]),
        Pasted::NoTarget => copied_only(NOT_PASTED[2]),
    }
}

async fn open(host: &Host, step: &Value, values: &Values) -> Result<Made, StepError> {
    let target = field(step, "url", values)?;
    if !url::same_target(text_of(step, "url"), &target) {
        return Err(StepError::new("bad-url", "the address would point somewhere else than what is written"));
    }
    host.open.open(Caller::default(), Open { target }).await.map_err(failed)?;
    Ok(Made::default())
}

async fn todo(host: &Host, step: &Value, values: &Values) -> Result<Made, StepError> {
    let title = field(step, "title", values)?;
    let title = js_trim(&title).to_owned();
    if title.is_empty() {
        return Err(nothing("the to-do has no title"));
    }
    let optional = |key: &str| field(step, key, values).map(|text| Some(text).filter(|text| !text.is_empty()));
    let add = Add { title, date: optional("date")?, project: optional("project")?, note: optional("note")?, ..Add::default() };
    let added = host.todos.add(Caller::default(), add).await.map_err(failed)?;
    Ok(output(Json::Str(added.get("id").and_then(Value::as_str).unwrap_or_default().to_owned())))
}

async fn note(host: &Host, step: &Value, values: &Values) -> Result<Made, StepError> {
    let append = field(step, "append", values)?;
    if append.is_empty() {
        return Err(nothing("there is no text to add to the note"));
    }
    host.notes.set(Caller::default(), NoteWrite { note: None, append: Some(append) }).await.map_err(failed)?;
    Ok(Made::default())
}

async fn ai(host: &Host, step: &Value, values: &Values) -> Result<Made, StepError> {
    let not_set = || StepError::new("ai-not-set", "no model is chosen");
    let status = host.ai.status(Caller::default(), AiWhich::default()).await.map_err(|_| not_set())?;
    if !status.ready {
        return Err(not_set());
    }
    let task = match text_of(step, "task") {
        "summarize" => Task::Summarize,
        "polish" => Task::Polish,
        "grammar" => Task::Grammar,
        "translate" => Task::Translate,
        _ => Task::Custom,
    };
    let prompt = step.get("prompt").map(|_| field(step, "prompt", values)).transpose()?;
    let request = Rewrite { text: field(step, "text", values)?, task, prompt, choice: None };
    let (out, heard) = collect::<Piece>();
    host.translator.rewrite(Caller::default(), request, out).await.map_err(failed)?;
    let mut answer = String::new();
    let mut local = status.local;
    for piece in heard.take().map_err(failed)? {
        match piece {
            Piece::Text { text } => answer.push_str(&text),
            Piece::From { local: here, .. } => local = here,
        }
        if answer.len() > MOST_OUTPUT {
            return Err(too_large());
        }
    }
    Ok(Made { output: Some(Json::Str(answer)), ai_local: Some(local), shown: None })
}

async fn command(host: &Host, step: &Value) -> Result<Made, StepError> {
    if step.get("args").is_some() || step.get("inputFrom").is_some() {
        return Err(StepError::new("unsupported", "a command cannot be given text or arguments yet"));
    }
    let plugin = text_of(step, "plugin");
    let plugin = if plugin.starts_with('@') { plugin.to_owned() } else { format!("@fuyu/{plugin}") };
    let run = CommandRun { plugin: plugin.clone(), id: text_of(step, "command").into() };
    host.commands.run(Caller::default(), run).await.map_err(|failure| match failure.code.as_str() {
        Failure::NOT_READY | "not-found" => StepError::new("plugin-missing", plugin.clone()),
        _ => failed(failure),
    })?;
    Ok(output(Json::Str(String::new())))
}

fn expand(path: &str, home: Option<&str>) -> String {
    let rest = if path == "~" { Some("") } else { path.strip_prefix("~/").or_else(|| path.strip_prefix(r"~\")) };
    match (rest, home) {
        (Some(""), Some(home)) => home.to_owned(),
        (Some(rest), Some(home)) => format!("{}/{rest}", home.trim_end_matches(['/', '\\'])),
        _ => path.to_owned(),
    }
}

fn hidden(name: &str) -> bool {
    let upper = name.to_uppercase();
    ["TOKEN", "KEY", "SECRET", "PASSWORD", "PASSWD"].iter().any(|word| upper.contains(word))
}

async fn secret_variables(process: &dyn Process, mac: bool) -> Result<Vec<String>, StepError> {
    let (program, args): (&str, &[&str]) = if mac { ("/usr/bin/env", &[]) } else { ("cmd", &["/d", "/c", "set"]) };
    let ask = ProgramRun { program: program.into(), args: args.iter().map(|arg| (*arg).to_owned()).collect(), ..ProgramRun::default() };
    let listed = process.run(Caller::default(), ask).await.map_err(|_| StepError::new("unavailable", "the environment could not be cleaned"))?;
    if listed.code != Some(0) || listed.truncated {
        return Err(StepError::new("unavailable", "the environment could not be cleaned"));
    }
    let mut names: Vec<String> = listed.stdout.lines().filter_map(|line| line.split_once('=')).map(|(name, _)| name.to_owned()).filter(|name| !name.is_empty() && hidden(name)).collect();
    crate::map::sort_by(&mut names, |a, b| a < b);
    names.dedup();
    Ok(names)
}

fn batch(path: &str) -> bool {
    let trimmed = path.trim_end_matches([' ', '.']).to_ascii_lowercase();
    trimmed.ends_with(".bat") || trimmed.ends_with(".cmd")
}

async fn program(host: &Host, job: &Job, step: &Value, values: &Values) -> Result<Made, StepError> {
    let folder = step.get("cwd").and_then(Value::as_str);
    let written = text_of(step, "program");
    let home = match [Some(written), folder].into_iter().flatten().any(|path| path.starts_with('~')) {
        true => host.files.known_dirs(Caller::default(), ()).await.map_err(failed)?.home,
        false => None,
    };
    let args = step.get("args").and_then(Value::as_array).into_iter().flatten();
    let args = args.map(|arg| filled(arg.as_str().unwrap_or_default(), values)).collect::<Result<Vec<_>, _>>()?;
    if args.iter().any(|arg| arg.contains('\0')) {
        return Err(StepError::new("bad-input", "an argument contains a NUL character"));
    }
    let stdin = step.get("stdin").map(|_| field(step, "stdin", values)).transpose()?;
    let cwd = folder.map(|folder| expand(folder, home.as_deref()));
    if let Some(cwd) = &cwd {
        let no_folder = || StepError::new("no-folder", folder.unwrap_or_default().to_owned());
        let found = host.files.stat(Caller::default(), Stat { paths: vec![cwd.clone()] }).await.map_err(|_| no_folder())?;
        if !found.first().is_some_and(|status| status.state == State::Present && status.kind == Some(Kind::Dir)) {
            return Err(no_folder());
        }
    }
    let name = expand(written, home.as_deref());
    let path = if name.contains(['/', '\\']) {
        name
    } else {
        let found = host.process.which(Caller::default(), Which { name: name.clone() }).await.map_err(failed)?;
        found.ok_or_else(|| StepError::new("not-found", name))?
    };
    if batch(&path) {
        return Err(StepError::new("bad-input", "a batch file runs only through a shell, and actions never use one"));
    }
    let run = ProgramRun {
        env_remove: secret_variables(&*host.process, job.mac).await?,
        program: path,
        args,
        cwd,
        stdin,
        timeout_ms: Some(step.get("timeoutMs").and_then(Value::as_u64).unwrap_or(RUN_MS)),
        max_output: Some(MOST_OUTPUT as u64),
        ..ProgramRun::default()
    };
    let done = host.process.run(Caller::default(), run).await.map_err(failed)?;
    if done.truncated {
        return Err(too_large());
    }
    if done.code != Some(0) {
        let lines: Vec<&str> = js_trim(&done.stderr).lines().collect();
        let said: String = lines[lines.len().saturating_sub(3)..].join(" ").chars().take(300).collect();
        let code = done.code.map_or_else(|| "a signal".into(), |code| code.to_string());
        return Err(StepError::new("exit", if said.is_empty() { code } else { format!("{code}: {said}") }));
    }
    Ok(output(Json::Str(done.stdout)))
}

fn secret_names(step: &Value) -> Vec<String> {
    let mut refs = Vec::new();
    ["headers", "body", "json"].iter().filter_map(|key| step.get(*key)).for_each(|value| crate::check::refs_in(value, &mut refs));
    let mut names: Vec<String> = refs.into_iter().filter_map(|found| if let Ref::Secret(name) = found { Some(name) } else { None }).collect();
    crate::map::sort_by(&mut names, |a, b| a < b);
    names.dedup();
    names
}

fn scrub(text: String, secrets: &[String]) -> String {
    secrets.iter().filter(|secret| !secret.is_empty()).fold(text, |text, secret| text.replace(secret.as_str(), "•••").replace(&encode_component(secret), "•••"))
}

struct Reply {
    status: u16,
    location: Option<String>,
    body: String,
}

async fn send(net: &dyn Net, request: Request) -> Result<Reply, StepError> {
    let (out, heard) = collect::<Chunk>();
    net.request(Caller::default(), request, out).await.map_err(|failure| match failure.code.as_str() {
        "timeout" => StepError::new("timeout", "the request timed out"),
        _ => StepError::new("network", failure.message),
    })?;
    let mut reply = Reply { status: 0, location: None, body: String::new() };
    for chunk in heard.take().map_err(failed)? {
        match chunk {
            Chunk::Head { status, headers, .. } => {
                reply.status = status;
                reply.location = headers.into_iter().find(|(name, _)| name.eq_ignore_ascii_case("location")).map(|(_, value)| value);
            }
            Chunk::Text { text } => reply.body.push_str(&text),
            _ => {}
        }
        if reply.body.len() > MOST_OUTPUT {
            return Err(StepError::new("too-large", "the response is larger than 1 MB"));
        }
    }
    Ok(reply)
}

fn redirected(from: &str, location: &str) -> Result<String, StepError> {
    let away = |why: &str| StepError::new("redirect", why.to_owned());
    let next = url::join(from, location).ok_or_else(|| away(location))?;
    let before = url::target(from, url::WEB).map_err(|why| away(&why))?;
    let after = url::target(&next, url::WEB).map_err(|why| away(&why))?;
    if before.host != after.host || (before.scheme == "https" && after.scheme != "https") {
        return Err(away(after.host.as_deref().unwrap_or(location)));
    }
    Ok(next)
}

async fn http(host: &Host, job: &Job, step: &Value, values: &Values) -> Result<Made, StepError> {
    let mut address = field(step, "url", values)?;
    if !url::same_target(text_of(step, "url"), &address) {
        return Err(StepError::new("bad-url", "the address would point somewhere else than what is written"));
    }
    let mut filling = values.clone();
    for name in secret_names(step) {
        let get = Get { name: format!("{}.{name}", job.secret_prefix), plugin: None };
        let found = host.secrets.get(Caller::default(), get).await.map_err(|_| StepError::new("unavailable", format!("the secret {name} is not filled in")))?;
        filling.secrets.insert(name, found.value);
    }
    let mut headers = Vec::new();
    for (name, value) in step.get("headers").and_then(Value::as_object).into_iter().flatten() {
        let value = filled(value.as_str().unwrap_or_default(), &filling)?;
        if value.contains(['\r', '\n']) {
            return Err(StepError::new("bad-input", format!("the header {name} would span more than one line")));
        }
        headers.push((name.clone(), value));
    }
    let mut body = None;
    if let Some(json) = step.get("json") {
        body = Some(render_value(json, &filling, MOST_OUTPUT).map_err(unfit)?.stringify(0));
        if !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("content-type")) {
            headers.push(("Content-Type".into(), "application/json".into()));
        }
    } else if step.get("body").is_some() {
        body = Some(field(step, "body", &filling)?);
    }
    let secrets: Vec<String> = filling.secrets.values().cloned().collect();
    let mut method = text_of(step, "method").to_owned();
    let timeout = step.get("timeoutMs").and_then(Value::as_u64).unwrap_or(HTTP_MS);
    for _ in 0..=MOST_REDIRECTS {
        let request = Request {
            method: method.clone(),
            url: address.clone(),
            headers: headers.clone(),
            body: body.iter().map(|text| Part::Text { text: text.clone() }).collect(),
            total_timeout_ms: u32::try_from(timeout).unwrap_or(u32::MAX),
            no_redirect: true,
            ..Request::default()
        };
        let reply = send(&*host.net, request).await.map_err(|error| StepError::new(&error.code, scrub(error.detail, &secrets)))?;
        if (300..400).contains(&reply.status)
            && let Some(location) = &reply.location
        {
            address = redirected(&address, location)?;
            if reply.status == 303 || (matches!(reply.status, 301 | 302) && method == "POST") {
                method = "GET".into();
                body = None;
            }
            continue;
        }
        if !(200..300).contains(&reply.status) {
            return Err(StepError::new("http-status", reply.status.to_string()));
        }
        let text = if method == "HEAD" { String::new() } else { reply.body };
        return Ok(output(match step.get("pick").and_then(Value::as_str) {
            Some(path) => {
                let picked = pick(&read_json(&text)?, path)?;
                if job.doc.get("format").and_then(Value::as_i64) == Some(2) { picked } else { Json::Str(picked.text()) }
            }
            None => Json::Str(text),
        }));
    }
    Err(StepError::new("redirect", "more than 5 redirects"))
}

pub async fn perform(host: &Host, job: &Job, step: &Value, kind: &str, values: &Values) -> Result<Made, StepError> {
    match kind {
        "transform" => changed(job, step, values),
        "show" => show(job, step, values),
        "copy" => {
            let text = field(step, "text", values)?;
            if js_trim(&text).is_empty() {
                return Err(nothing("there is no text to copy"));
            }
            copy(&*host.clipboard, text).await?;
            Ok(Made::default())
        }
        "paste" => {
            let text = field(step, "text", values)?;
            if text.is_empty() {
                return Err(nothing("there is no text to paste"));
            }
            let enter = step.get("enter").and_then(Value::as_bool) == Some(true);
            type_into(&*host.clipboard, &*host.paste, text, enter).await?;
            Ok(Made::default())
        }
        "openUrl" => open(host, step, values).await,
        "todo" => todo(host, step, values).await,
        "note" => note(host, step, values).await,
        "ai" => ai(host, step, values).await,
        "command" => command(host, step).await,
        "run" => program(host, job, step, values).await,
        "http" => http(host, job, step, values).await,
        _ => Err(StepError::new("unsupported", kind.to_owned())),
    }
}

pub fn secrets_of(doc: &Value) -> Vec<String> {
    fn walk(list: Option<&Value>, names: &mut Vec<String>) {
        for step in list.and_then(Value::as_array).into_iter().flatten() {
            names.extend(secret_names(step));
            walk(step.get("then"), names);
            walk(step.get("else"), names);
        }
    }
    let mut names = Vec::new();
    walk(doc.get("steps"), &mut names);
    crate::map::sort_by(&mut names, |a, b| a < b);
    names.dedup();
    names
}

pub fn supported(doc: &Value) -> Result<(), &'static str> {
    fn walk(list: Option<&Value>) -> Option<&'static str> {
        list.and_then(Value::as_array).into_iter().flatten().find_map(|step| match step.get("type").and_then(Value::as_str) {
            Some("service") => Some("unsupported.service"),
            Some("intent") => Some("unsupported.intent"),
            Some("command") if step.get("args").is_some() || step.get("inputFrom").is_some() => Some("unsupported.command"),
            _ => walk(step.get("then")).or_else(|| walk(step.get("else"))),
        })
    }
    walk(doc.get("steps")).map_or(Ok(()), Err)
}

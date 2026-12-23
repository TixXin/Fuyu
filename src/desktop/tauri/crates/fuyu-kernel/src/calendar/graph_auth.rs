use std::{
    collections::BTreeMap,
    future::Future,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, PoisonError,
    },
    time::{Duration, Instant},
};

use chrono::Utc;
use serde_json::{json, Value};

use super::{
    graph::{self, GRAPH_BASE},
    sources::{self, CalendarSource, SourceKind, SubCalendar},
};
use crate::plugin_kernel::accounts::{challenge, form, verifier};
use fuyu_base::user_error::UserError;

const AUTHORIZE_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const SCOPES: &str = "offline_access User.Read Calendars.Read";
const CLIENT_ID_VAR: &str = "FUYU_MS_GRAPH_CLIENT_ID";
const CALLBACK_PATH: &str = "/callback";
const SIGN_IN_WAIT: Duration = Duration::from_secs(300);
const STALE_BEFORE: Duration = Duration::from_secs(300);
const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Fuyu</title><p style=\"font:16px system-ui;margin:3em;text-align:center\">已授权，可以关掉这个标签页回到浮屿了。<br>Authorized. You can close this tab and go back to Fuyu.</p>";
const FAIL_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Fuyu</title><p style=\"font:16px system-ui;margin:3em;text-align:center\">没有完成授权，请回到浮屿再试一次。<br>Sign-in did not finish. Go back to Fuyu and try again.</p>";

static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
static ACCESS: Mutex<BTreeMap<String, (String, i64)>> = Mutex::new(BTreeMap::new());

pub struct Access {
    pub token: String,
    pub rotated: Option<String>,
}

struct Tokens {
    access: String,
    refresh: Option<String>,
    lasts: Duration,
}

struct Waiting;

impl Waiting {
    fn take() -> Option<Self> {
        BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| Self)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

fn valid_client_id(id: &str) -> bool {
    id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

pub fn client_id() -> Option<String> {
    let from_env = std::env::var(CLIENT_ID_VAR).ok();
    from_env.or_else(|| option_env!("FUYU_MS_GRAPH_CLIENT_ID").map(str::to_owned)).map(|id| id.trim().to_owned()).filter(|id| valid_client_id(id))
}

pub fn not_configured() -> UserError {
    UserError::new("calendar.graphNotConfigured", "Signing in with Microsoft is not set up in this build yet.")
}

fn internal(error: impl std::fmt::Display) -> UserError {
    UserError::new("internal", "Something went wrong inside the island.").detail(error)
}

pub fn secret_json(refresh: &str) -> String {
    json!({ "refreshToken": refresh, "tenantId": "common" }).to_string()
}

fn refresh_of(secret: &str) -> Option<String> {
    let value: Value = serde_json::from_str(secret).ok()?;
    value.get("refreshToken").and_then(Value::as_str).filter(|token| !token.is_empty()).map(str::to_owned)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn forget_access(id: &str) {
    lock(&ACCESS).remove(id);
}

fn reauth() -> UserError {
    UserError::new("calendar.graphReauth", "The Microsoft sign-in has expired; sign in again.")
}

fn answered_error(body: &Value, refreshing: bool) -> Option<UserError> {
    let error = body.get("error").and_then(Value::as_str)?;
    let description: String = body.get("error_description").and_then(Value::as_str).unwrap_or_default().chars().take(200).collect();
    Some(match error {
        "invalid_grant" | "interaction_required" | "consent_required" if refreshing => reauth(),
        "access_denied" => UserError::new("calendar.graphAuthCancelled", "The Microsoft sign-in was cancelled."),
        "admin_consent_required" | "consent_required" | "interaction_required" => {
            UserError::new("calendar.graphConsentRequired", "Microsoft needs this organization's admin to approve the calendar access.")
        }
        _ => UserError::new("calendar.graphAuthFailed", "The Microsoft sign-in did not work.").detail(format!("{error}: {description}")),
    })
}

fn tokens_from(body: &Value, refreshing: bool) -> Result<Tokens, UserError> {
    if let Some(error) = answered_error(body, refreshing) {
        return Err(error);
    }
    let text = |key: &str| body.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned);
    let access = text("access_token").ok_or_else(|| UserError::new("calendar.graphAuthFailed", "The Microsoft sign-in did not work.").detail("no access token in the answer"))?;
    let lasts = Duration::from_secs(body.get("expires_in").and_then(Value::as_u64).unwrap_or(3600));
    Ok(Tokens { access, refresh: text("refresh_token"), lasts })
}

pub async fn post_form(url: String, body: String) -> Result<Value, UserError> {
    let builder = reqwest::Client::builder().timeout(Duration::from_secs(20)).user_agent(concat!("Fuyu/", env!("CARGO_PKG_VERSION")));
    let client = crate::system::proxy::apply_reqwest(builder)?
        .build()
        .map_err(|error| super::fetch::http_error(UserError::new("http.client", "Could not set up the connection."), error))?;
    let response = client
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(body)
        .send()
        .await
        .map_err(|error| super::fetch::http_error(UserError::new("calendar.unreachable", "Could not reach the calendar."), error))?;
    response.json::<Value>().await.map_err(|error| super::fetch::http_error(UserError::new("calendar.read", "Could not read the calendar."), error))
}

fn ends_at(now_ms: i64, lasts: Duration) -> i64 {
    now_ms.saturating_add(i64::try_from(lasts.as_millis()).unwrap_or(i64::MAX))
}

pub async fn access_token<P, F>(id: &str, secret: &str, client_id: &str, post: P) -> Result<Access, UserError>
where
    P: FnOnce(String, String) -> F,
    F: Future<Output = Result<Value, UserError>>,
{
    access_token_at(Utc::now().timestamp_millis(), id, secret, client_id, post).await
}

async fn access_token_at<P, F>(now_ms: i64, id: &str, secret: &str, client_id: &str, post: P) -> Result<Access, UserError>
where
    P: FnOnce(String, String) -> F,
    F: Future<Output = Result<Value, UserError>>,
{
    if let Some((token, _)) = lock(&ACCESS).get(id).cloned().filter(|(_, until)| *until > ends_at(now_ms, STALE_BEFORE)) {
        return Ok(Access { token, rotated: None });
    }
    let refresh = refresh_of(secret).ok_or_else(reauth)?;
    let body = form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", client_id), ("scope", SCOPES)]);
    let answer = post(TOKEN_URL.to_string(), body).await?;
    let tokens = tokens_from(&answer, true).inspect_err(|error| {
        if error.code() == "calendar.graphReauth" {
            forget_access(id);
        }
    })?;
    lock(&ACCESS).insert(id.to_string(), (tokens.access.clone(), ends_at(now_ms, tokens.lasts)));
    Ok(Access { token: tokens.access, rotated: tokens.refresh.filter(|new| *new != refresh) })
}

pub fn authorize_url(client_id: &str, redirect: &str, state: &str, verifier: &str) -> Result<String, UserError> {
    let mut url = reqwest::Url::parse(AUTHORIZE_URL).map_err(internal)?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", redirect)
        .append_pair("response_mode", "query")
        .append_pair("scope", SCOPES)
        .append_pair("state", state)
        .append_pair("code_challenge", &challenge(verifier))
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");
    Ok(url.into())
}

fn code_from(request_line: &str, state: &str) -> Result<Option<String>, UserError> {
    let Some(target) = request_line.split_whitespace().nth(1) else { return Ok(None) };
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{target}")).map_err(internal)?;
    if url.path() != CALLBACK_PATH {
        return Ok(None);
    }
    let pairs: BTreeMap<String, String> = url.query_pairs().into_owned().collect();
    if pairs.get("state").map(String::as_str) != Some(state) {
        return Err(UserError::new("calendar.graphAuthFailed", "The Microsoft sign-in did not work.").detail("the answer did not carry this sign-in's state"));
    }
    if pairs.contains_key("error") {
        let body = json!({ "error": pairs.get("error"), "error_description": pairs.get("error_description") });
        return Err(answered_error(&body, false).unwrap_or_else(|| UserError::new("calendar.graphAuthFailed", "The Microsoft sign-in did not work.")));
    }
    pairs
        .get("code")
        .cloned()
        .map(Some)
        .ok_or_else(|| UserError::new("calendar.graphAuthFailed", "The Microsoft sign-in did not work.").detail("the answer has no code"))
}

fn answer(mut stream: &TcpStream, status: &str, body: &str) {
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}", body.len());
}

fn wait_for_code(listener: &TcpListener, state: &str, cancel: &AtomicBool, wait: Duration) -> Result<String, UserError> {
    let deadline = Instant::now() + wait;
    listener.set_nonblocking(true).map_err(internal)?;
    while Instant::now() < deadline {
        if cancel.load(Ordering::Acquire) {
            return Err(UserError::new("calendar.graphAuthCancelled", "The Microsoft sign-in was cancelled."));
        }
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).map_err(internal)?;
                stream.set_read_timeout(Some(Duration::from_secs(5))).map_err(internal)?;
                let mut line = String::new();
                let _ = BufReader::new(&stream).read_line(&mut line);
                match code_from(&line, state) {
                    Ok(Some(code)) => {
                        answer(&stream, "200 OK", DONE_PAGE);
                        return Ok(code);
                    }
                    Ok(None) => answer(&stream, "404 Not Found", ""),
                    Err(error) => {
                        answer(&stream, "400 Bad Request", FAIL_PAGE);
                        return Err(error);
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => return Err(internal(error)),
        }
    }
    Err(UserError::new("calendar.graphAuthTimeout", "Nobody finished the Microsoft sign-in within five minutes."))
}

pub struct Finished {
    pub refresh: String,
    pub access: String,
    pub lasts: Duration,
    pub account: String,
    pub calendars: Vec<SubCalendar>,
}

pub async fn finish<P, F>(base: &str, client_id: &str, code: &str, redirect: &str, verifier: &str, post: P) -> Result<Finished, UserError>
where
    P: FnOnce(String, String) -> F,
    F: Future<Output = Result<Value, UserError>>,
{
    let body = form(&[("grant_type", "authorization_code"), ("code", code), ("redirect_uri", redirect), ("client_id", client_id), ("code_verifier", verifier), ("scope", SCOPES)]);
    let tokens = tokens_from(&post(TOKEN_URL.to_string(), body).await?, false)?;
    let refresh = tokens.refresh.ok_or_else(|| UserError::new("calendar.graphAuthFailed", "The Microsoft sign-in did not work.").detail("no refresh token in the answer"))?;
    let (me, calendars) = graph::profile(base, &tokens.access).await?;
    let account = graph::account_of(&me).ok_or_else(|| UserError::new("calendar.graphAuthFailed", "The Microsoft sign-in did not work.").detail("the account has no mail address"))?;
    Ok(Finished { refresh, access: tokens.access, lasts: tokens.lasts, account, calendars: graph::sub_calendars(&calendars) })
}

pub fn merge_source(saved: &mut Vec<CalendarSource>, requested: Option<&str>, account: &str, name: Option<&str>, calendars: Vec<SubCalendar>, new_id: String) -> Result<CalendarSource, UserError> {
    let known = |source: &CalendarSource| {
        source.kind == SourceKind::MicrosoftGraph && (requested == Some(source.id.as_str()) || (requested.is_none() && source.username.eq_ignore_ascii_case(account)))
    };
    if let Some(source) = saved.iter_mut().find(|source| known(source)) {
        source.username = account.to_string();
        source.calendars = calendars;
        return Ok(source.clone());
    }
    sources::has_room(saved)?;
    let name = name.map(|name| name.trim().chars().take(40).collect::<String>()).filter(|name| !name.is_empty()).unwrap_or_else(|| account.to_string());
    let source = CalendarSource { id: new_id, kind: SourceKind::MicrosoftGraph, name, url: String::new(), host: "graph.microsoft.com".into(), username: account.to_string(), calendars };
    saved.push(source.clone());
    Ok(source)
}

fn keep_account(
    dir: &Path,
    requested: Option<&str>,
    account: &str,
    name: Option<&str>,
    calendars: &[SubCalendar],
    new_id: String,
    save_secret: impl FnOnce(&str) -> Result<(), UserError>,
) -> Result<CalendarSource, UserError> {
    let id = merge_source(&mut sources::read(dir)?, requested, account, name, calendars.to_vec(), new_id.clone())?.id;
    save_secret(&id)?;
    let kept = sources::change(dir, |saved| merge_source(saved, Some(&id), account, name, calendars.to_vec(), id.clone()));
    kept.inspect_err(|_| {
        if id == new_id {
            let _ = sources::delete_secret(&id);
        }
    })
}

pub fn cancel() {
    CANCEL.store(true, Ordering::Release);
}

pub async fn sign_in(open_url: impl FnOnce(String) -> Result<(), UserError>, dir: &Path, name: Option<String>, requested: Option<String>) -> Result<CalendarSource, UserError> {
    let client_id = client_id().ok_or_else(not_configured)?;
    if requested.is_none() {
        sources::has_room(&sources::read(dir)?)?;
    }
    let _waiting = Waiting::take().ok_or_else(|| UserError::new("calendar.graphBusy", "Another Microsoft sign-in is already waiting for the browser."))?;
    CANCEL.store(false, Ordering::Release);
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(internal)?;
    let port = listener.local_addr().map_err(internal)?.port();
    let redirect = format!("http://127.0.0.1:{port}{CALLBACK_PATH}");
    let (state, verifier) = (verifier().map_err(internal)?, verifier().map_err(internal)?);
    let url = authorize_url(&client_id, &redirect, &state, &verifier)?;
    open_url(url)?;
    let waiting_state = state.clone();
    let code = tokio::task::spawn_blocking(move || wait_for_code(&listener, &waiting_state, &CANCEL, SIGN_IN_WAIT)).await.map_err(internal)??;
    let finished = finish(GRAPH_BASE, &client_id, &code, &redirect, &verifier, post_form).await.map_err(|error| sanitize(error, &code, &verifier))?;
    let id = format!("cal-{}", Utc::now().timestamp_millis());
    let dir = dir.to_path_buf();
    let keep = (finished.access.clone(), ends_at(Utc::now().timestamp_millis(), finished.lasts));
    let secret = secret_json(&finished.refresh);
    let source = tokio::task::spawn_blocking(move || {
        let source = keep_account(&dir, requested.as_deref(), &finished.account, name.as_deref(), &finished.calendars, id, |id| sources::save_secret(id, &secret))?;
        lock(&ACCESS).insert(source.id.clone(), keep);
        Ok::<_, UserError>(source)
    })
    .await
    .map_err(internal)??;
    Ok(source)
}

fn sanitize(error: UserError, code: &str, verifier: &str) -> UserError {
    crate::integration_health::sanitize_user_error(error, &[code, verifier])
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;

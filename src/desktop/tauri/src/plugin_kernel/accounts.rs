use std::{
    collections::BTreeMap,
    future::Future,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use plugin_base::{host_service, ServeError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use super::secrets::{self, SystemVault, Vault};

const SIGN_IN_WAIT: Duration = Duration::from_secs(300);
const REFRESH_BEFORE_MS: u64 = 120_000;
const DEFAULT_ACCOUNT: &str = "default";
const CALLBACK_PATH: &str = "/callback";
const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Fuyu</title><p style=\"font:16px system-ui;margin:3em;text-align:center\">登录完成，可以回到浮屿了。<br>Signed in. You can go back to Fuyu.</p>";

static APP: OnceLock<AppHandle> = OnceLock::new();
static BUSY: AtomicBool = AtomicBool::new(false);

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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignInProvider {
    authorize_url: String,
    exchange_url: String,
    client_id: String,
    #[serde(default)]
    scopes: Vec<String>,
    #[serde(default)]
    extra_params: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Stored {
    access_token: String,
    token_type: String,
    refresh_token: Option<String>,
    expires_at: Option<u64>,
    scopes: Vec<String>,
    exchange_url: String,
    client_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignInStatus {
    account: String,
    signed_in: bool,
    expires_at: Option<u64>,
    scopes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignedResponse {
    status: u16,
    content_type: Option<String>,
    body: String,
}

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
}

pub(super) fn verifier() -> Result<String, String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| format!("could not make a PKCE verifier: {error}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub(super) fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub(super) fn account_of(account: Option<String>) -> Result<String, ServeError> {
    let account = account.unwrap_or_else(|| DEFAULT_ACCOUNT.to_owned());
    let fits = !account.is_empty() && account.len() <= 64 && account.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if fits {
        Ok(account)
    } else {
        Err(ServeError::new("bad-params", "accounts/v1: an account name is 1-64 letters, digits, '-', '_' or '.'"))
    }
}

pub(super) fn check_provider(provider: &SignInProvider) -> Result<(), ServeError> {
    for (field, url) in [("authorizeUrl", &provider.authorize_url), ("exchangeUrl", &provider.exchange_url)] {
        let parsed = reqwest::Url::parse(url).map_err(|_| ServeError::new("bad-params", format!("accounts/v1: provider.{field} is not a URL")))?;
        if parsed.scheme() != "https" {
            return Err(ServeError::new("bad-params", format!("accounts/v1: provider.{field} must use https")));
        }
    }
    if provider.client_id.trim().is_empty() {
        return Err(ServeError::new("bad-params", "accounts/v1: provider.clientId is required"));
    }
    Ok(())
}

pub(super) fn authorize_url(provider: &SignInProvider, redirect: &str, state: &str, verifier: &str) -> Result<String, String> {
    let mut url = reqwest::Url::parse(&provider.authorize_url).map_err(|error| error.to_string())?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("response_type", "code").append_pair("client_id", &provider.client_id).append_pair("redirect_uri", redirect).append_pair("state", state);
        query.append_pair("code_challenge", &challenge(verifier)).append_pair("code_challenge_method", "S256");
        if !provider.scopes.is_empty() {
            query.append_pair("scope", &provider.scopes.join(" "));
        }
        for (key, value) in &provider.extra_params {
            query.append_pair(key, value);
        }
    }
    Ok(url.into())
}

pub(super) fn code_from(request_line: &str, state: &str) -> Result<Option<String>, String> {
    let Some(target) = request_line.split_whitespace().nth(1) else { return Ok(None) };
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{target}")).map_err(|error| error.to_string())?;
    if url.path() != CALLBACK_PATH {
        return Ok(None);
    }
    let pairs: BTreeMap<String, String> = url.query_pairs().into_owned().collect();
    if pairs.get("state").map(String::as_str) != Some(state) {
        return Err("the sign-in answer did not carry the state this sign-in sent".into());
    }
    if let Some(error) = pairs.get("error") {
        return Err(format!("the provider refused the sign-in: {error}"));
    }
    pairs.get("code").cloned().map(Some).ok_or_else(|| "the sign-in answer has no code".into())
}

fn answer(mut stream: &TcpStream, status: &str, body: &str) {
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}", body.len());
}

pub(super) fn wait_for_code(listener: &TcpListener, state: &str, wait: Duration) -> Result<String, String> {
    let deadline = Instant::now() + wait;
    listener.set_nonblocking(true).map_err(|error| error.to_string())?;
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).map_err(|error| error.to_string())?;
                stream.set_read_timeout(Some(Duration::from_secs(5))).map_err(|error| error.to_string())?;
                let mut line = String::new();
                let _ = BufReader::new(&stream).read_line(&mut line);
                match code_from(&line, state) {
                    Ok(Some(code)) => {
                        answer(&stream, "200 OK", DONE_PAGE);
                        return Ok(code);
                    }
                    Ok(None) => answer(&stream, "404 Not Found", ""),
                    Err(error) => {
                        answer(&stream, "400 Bad Request", "");
                        return Err(error);
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("nobody finished signing in within five minutes".into())
}

pub(super) fn form(pairs: &[(&str, &str)]) -> String {
    let Ok(mut url) = reqwest::Url::parse("http://form.invalid/") else { return String::new() };
    url.query_pairs_mut().extend_pairs(pairs);
    url.query().unwrap_or_default().to_owned()
}

pub(super) fn stored_from(body: &Value, now: u64, exchange_url: &str, client_id: &str, previous: Option<&Stored>, asked: &[String]) -> Result<Stored, String> {
    let text = |key: &str| body.get(key).and_then(Value::as_str).map(str::to_owned);
    if let Some(error) = text("error") {
        return Err(text("error_description").map_or(error.clone(), |detail| format!("{error}: {detail}")));
    }
    let access_token = text("access_token").ok_or("the provider answered without an access token")?;
    let expires_at = body.get("expires_in").and_then(Value::as_u64).map(|seconds| now.saturating_add(seconds.saturating_mul(1000)));
    let scopes = text("scope").map_or_else(|| previous.map_or_else(|| asked.to_vec(), |old| old.scopes.clone()), |scope| scope.split_whitespace().map(str::to_owned).collect());
    Ok(Stored {
        access_token,
        token_type: text("token_type").unwrap_or_else(|| "Bearer".into()),
        refresh_token: text("refresh_token").or_else(|| previous.and_then(|old| old.refresh_token.clone())),
        expires_at,
        scopes,
        exchange_url: exchange_url.to_owned(),
        client_id: client_id.to_owned(),
    })
}

pub(super) fn needs_refresh(stored: &Stored, now: u64) -> bool {
    stored.expires_at.is_some_and(|at| at <= now.saturating_add(REFRESH_BEFORE_MS))
}

fn vault_service(plugin: &str) -> String {
    format!("{}.accounts", secrets::service_of(plugin))
}

pub(super) fn load(vault: &dyn Vault, plugin: &str, account: &str) -> Result<Option<Stored>, ServeError> {
    let text = vault.get(&vault_service(plugin), account).map_err(|why| ServeError::new("failed", format!("accounts/v1: the credential store failed: {why}")))?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

pub(super) fn save(vault: &dyn Vault, plugin: &str, account: &str, stored: &Stored) -> Result<(), ServeError> {
    let text = serde_json::to_string(stored).map_err(|error| ServeError::new("failed", error.to_string()))?;
    vault.set(&vault_service(plugin), account, &text).map_err(|why| ServeError::new("failed", format!("accounts/v1: the credential store failed: {why}")))
}

pub(super) fn status_of(account: &str, stored: Option<&Stored>) -> SignInStatus {
    SignInStatus { account: account.to_owned(), signed_in: stored.is_some(), expires_at: stored.and_then(|stored| stored.expires_at), scopes: stored.map(|stored| stored.scopes.clone()).unwrap_or_default() }
}

async fn post_form(url: &str, body: String) -> Result<Value, String> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(20)).build().map_err(|error| error.to_string())?;
    let response = client
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(body)
        .send()
        .await
        .map_err(|error| format!("could not reach the provider: {}", error.without_url()))?;
    response.json::<Value>().await.map_err(|error| format!("the provider's answer is not JSON: {}", error.without_url()))
}

fn expired(account: &str, reason: &str) -> ServeError {
    ServeError::new("expired", format!("accounts/v1: {account} needs signing in again: {reason}"))
}

fn check_plugin(plugin: &str) -> Result<(), ServeError> {
    if plugin.is_empty() || plugin.len() > 214 {
        return Err(ServeError::new("bad-params", "accounts/v1 needs the calling plugin"));
    }
    Ok(())
}

#[host_service("pluginKernel.accountSignIn", timeout_ms = 330000)]
async fn sign_in(plugin: String, provider: SignInProvider, account: Option<String>) -> Result<SignInStatus, ServeError> {
    check_plugin(&plugin)?;
    check_provider(&provider)?;
    let account = account_of(account)?;
    let _waiting = Waiting::take().ok_or_else(|| ServeError::new("busy", "accounts/v1: another sign-in is waiting for the browser"))?;
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|error| ServeError::new("failed", format!("accounts/v1: could not open a local port: {error}")))?;
    let port = listener.local_addr().map_err(|error| ServeError::new("failed", error.to_string()))?.port();
    let redirect = format!("http://127.0.0.1:{port}{CALLBACK_PATH}");
    let (state, verifier) = (verifier().map_err(|error| ServeError::new("failed", error))?, verifier().map_err(|error| ServeError::new("failed", error))?);
    let url = authorize_url(&provider, &redirect, &state, &verifier).map_err(|error| ServeError::new("bad-params", error))?;
    let app = APP.get().ok_or_else(|| ServeError::new("not-ready", "accounts/v1: the app is still starting"))?;
    app.opener().open_url(url, None::<&str>).map_err(|error| ServeError::new("failed", format!("accounts/v1: could not open the browser: {error}")))?;
    let code = wait_for_code(&listener, &state, SIGN_IN_WAIT).map_err(|error| ServeError::new("cancelled", format!("accounts/v1: {error}")))?;
    drop(listener);
    let body = form(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &redirect), ("client_id", &provider.client_id), ("code_verifier", &verifier)]);
    let answer = post_form(&provider.exchange_url, body).await.map_err(|error| ServeError::new("failed", format!("accounts/v1: {error}")))?;
    let stored = stored_from(&answer, now_ms(), &provider.exchange_url, &provider.client_id, None, &provider.scopes).map_err(|error| ServeError::new("refused", format!("accounts/v1: {error}")))?;
    save(&SystemVault, &plugin, &account, &stored)?;
    Ok(status_of(&account, Some(&stored)))
}

#[host_service("pluginKernel.accountStatus")]
fn status(plugin: String, account: Option<String>) -> Result<SignInStatus, ServeError> {
    check_plugin(&plugin)?;
    let account = account_of(account)?;
    Ok(status_of(&account, load(&SystemVault, &plugin, &account)?.as_ref()))
}

pub(super) async fn usable<V, P, F>(vault: &V, plugin: &str, account: &str, now: u64, post: P) -> Result<Stored, ServeError>
where
    V: Vault,
    P: FnOnce(String, String) -> F,
    F: Future<Output = Result<Value, String>>,
{
    let stored = load(vault, plugin, account)?.ok_or_else(|| ServeError::new("signed-out", format!("accounts/v1: {account} is not signed in")))?;
    if !needs_refresh(&stored, now) {
        return Ok(stored);
    }
    let refresh = stored.refresh_token.clone().ok_or_else(|| expired(account, "the access token ran out and the provider gave no way to renew it"))?;
    let body = form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &stored.client_id)]);
    let answer = post(stored.exchange_url.clone(), body).await.map_err(|error| expired(account, &error))?;
    let renewed = stored_from(&answer, now, &stored.exchange_url, &stored.client_id, Some(&stored), &stored.scopes).map_err(|error| expired(account, &error))?;
    save(vault, plugin, account, &renewed)?;
    Ok(renewed)
}

pub(super) fn forget(vault: &dyn Vault, plugin: &str, account: &str) -> Result<SignInStatus, ServeError> {
    vault.delete(&vault_service(plugin), account).map_err(|why| ServeError::new("failed", format!("accounts/v1: the credential store failed: {why}")))?;
    Ok(status_of(account, None))
}

pub(super) fn check_request(url: &str, method: &str) -> Result<reqwest::Method, ServeError> {
    let parsed = reqwest::Url::parse(url).map_err(|_| ServeError::new("bad-params", "accounts/v1 request: url is not a URL"))?;
    if parsed.scheme() != "https" {
        return Err(ServeError::new("bad-params", "accounts/v1 request: the url must use https"));
    }
    let method = method.to_ascii_uppercase();
    if !["GET", "POST", "PUT", "PATCH", "DELETE"].contains(&method.as_str()) {
        return Err(ServeError::new("bad-params", format!("accounts/v1 request: {method} is not a method it sends")));
    }
    reqwest::Method::from_bytes(method.as_bytes()).map_err(|error| ServeError::new("bad-params", error.to_string()))
}

#[host_service("pluginKernel.accountRequest", timeout_ms = 60000)]
async fn request(plugin: String, account: Option<String>, url: String, method: Option<String>, headers: Option<BTreeMap<String, String>>, body: Option<String>) -> Result<SignedResponse, ServeError> {
    check_plugin(&plugin)?;
    let account = account_of(account)?;
    let method = check_request(&url, method.as_deref().unwrap_or("GET"))?;
    let stored = usable(&SystemVault, &plugin, &account, now_ms(), |url, body| async move { post_form(&url, body).await }).await?;
    let client = reqwest::Client::builder().timeout(Duration::from_secs(45)).build().map_err(|error| ServeError::new("failed", error.to_string()))?;
    let mut call = client.request(method, &url);
    for (name, value) in headers.unwrap_or_default() {
        if !name.eq_ignore_ascii_case("authorization") {
            call = call.header(name, value);
        }
    }
    call = call.header("Authorization", format!("{} {}", stored.token_type, stored.access_token));
    if let Some(body) = body {
        call = call.body(body);
    }
    let response = call.send().await.map_err(|error| ServeError::new("failed", format!("accounts/v1 request: {}", error.without_url())))?;
    let status = response.status().as_u16();
    let content_type = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).map(str::to_owned);
    let body = response.text().await.map_err(|error| ServeError::new("failed", format!("accounts/v1 request: {}", error.without_url())))?;
    Ok(SignedResponse { status, content_type, body })
}

#[host_service("pluginKernel.accountSignOut")]
fn sign_out(plugin: String, account: Option<String>) -> Result<SignInStatus, ServeError> {
    check_plugin(&plugin)?;
    let account = account_of(account)?;
    forget(&SystemVault, &plugin, &account)
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;

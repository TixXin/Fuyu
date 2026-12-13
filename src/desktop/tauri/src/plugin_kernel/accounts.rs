use std::{collections::BTreeMap, net::TcpListener, sync::OnceLock};

use fuyu_kernel::plugin_kernel::accounts::{
    account_of, authorize_url, check_plugin, check_provider, forget, load, now_ms, post_form,
    save, send_signed_request, status_of, stored_from, wait_for_code, SignInProvider,
    SignInStatus, SignedResponse, Waiting, CALLBACK_PATH, SIGN_IN_WAIT,
};
pub(crate) use fuyu_kernel::plugin_kernel::accounts::{challenge, form, verifier};
use plugin_base::{host_service, ServeError};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use super::secrets::{ensure_service_mapper, SystemVault};

static APP: OnceLock<AppHandle> = OnceLock::new();

pub(super) fn init(app: &AppHandle) {
    ensure_service_mapper();
    let _ = APP.set(app.clone());
}

#[host_service("pluginKernel.accountSignIn", timeout_ms = 330000)]
async fn sign_in(plugin: String, provider: SignInProvider, account: Option<String>) -> Result<SignInStatus, ServeError> {
    ensure_service_mapper();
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
    ensure_service_mapper();
    check_plugin(&plugin)?;
    let account = account_of(account)?;
    Ok(status_of(&account, load(&SystemVault, &plugin, &account)?.as_ref()))
}

#[host_service("pluginKernel.accountRequest", timeout_ms = 60000)]
async fn request(plugin: String, account: Option<String>, url: String, method: Option<String>, headers: Option<BTreeMap<String, String>>, body: Option<String>) -> Result<SignedResponse, ServeError> {
    ensure_service_mapper();
    send_signed_request(&SystemVault, &plugin, account, &url, method.as_deref(), headers, body).await
}

#[host_service("pluginKernel.accountSignOut")]
fn sign_out(plugin: String, account: Option<String>) -> Result<SignInStatus, ServeError> {
    ensure_service_mapper();
    check_plugin(&plugin)?;
    let account = account_of(account)?;
    forget(&SystemVault, &plugin, &account)
}

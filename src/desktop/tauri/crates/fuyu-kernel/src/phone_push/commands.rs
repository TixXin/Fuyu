use std::{sync::Arc, thread};

use fuyu_base::user_error::UserError;
use serde::Deserialize;

use crate::commands::{CommandError, CommandTable};

use super::{
    send_bark_push_with_key, session_locked, user_idle_seconds, validate_bark_key, BarkVault,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveBarkKeyParams {
    key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SendBarkPushParams {
    server: String,
    title: String,
    body: String,
    group: String,
}

pub type ProxyHook =
    Arc<dyn Fn(reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError> + Send + Sync>;

#[derive(Clone)]
pub struct PhonePushCommandEnv {
    pub vault: Arc<dyn BarkVault>,
    pub user_agent: String,
    pub apply_proxy: ProxyHook,
}

impl PhonePushCommandEnv {
    pub fn new(vault: Arc<dyn BarkVault>, user_agent: impl Into<String>) -> Self {
        Self {
            vault,
            user_agent: user_agent.into(),
            apply_proxy: Arc::new(Ok),
        }
    }

    pub fn with_proxy(mut self, apply_proxy: ProxyHook) -> Self {
        self.apply_proxy = apply_proxy;
        self
    }
}

fn run_async<T: Send>(
    label: &str,
    future: impl std::future::Future<Output = Result<T, UserError>> + Send,
) -> Result<T, CommandError> {
    thread::scope(|scope| {
        let joined = scope
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| {
                        CommandError::failed(format!("{label}: failed to start runtime: {error}"))
                    })?;
                runtime.block_on(future).map_err(CommandError::from)
            })
            .join();
        match joined {
            Ok(result) => result,
            Err(_) => Err(CommandError::failed(format!("{label}: worker thread panicked"))),
        }
    })
}

pub fn register(table: &mut CommandTable, env: PhonePushCommandEnv) -> Result<(), String> {
    let vault = Arc::clone(&env.vault);
    table.register_typed("has_bark_key", move |_: EmptyParams, _| {
        Ok(vault.read()?.is_some())
    })?;

    let vault = Arc::clone(&env.vault);
    table.register_typed("save_bark_key", move |params: SaveBarkKeyParams, _| {
        let normalized = validate_bark_key(&params.key)?;
        vault.write(&normalized)?;
        Ok(())
    })?;

    let vault = Arc::clone(&env.vault);
    table.register_typed("delete_bark_key", move |_: EmptyParams, _| {
        vault.delete()?;
        Ok(())
    })?;

    let send_env = env.clone();
    table.register_typed("send_bark_push", move |params: SendBarkPushParams, _| {
        let key = send_env.vault.read()?;
        let user_agent = send_env.user_agent.clone();
        let apply_proxy = Arc::clone(&send_env.apply_proxy);
        run_async("send_bark_push", async move {
            send_bark_push_with_key(
                key,
                &params.server,
                &params.title,
                &params.body,
                &params.group,
                &user_agent,
                |builder| apply_proxy(builder),
            )
            .await
        })
    })?;

    table.register_typed("get_user_idle_seconds", move |_: EmptyParams, _| {
        Ok(user_idle_seconds())
    })?;

    table.register_typed("is_session_locked", move |_: EmptyParams, _| {
        Ok(session_locked())
    })?;

    Ok(())
}

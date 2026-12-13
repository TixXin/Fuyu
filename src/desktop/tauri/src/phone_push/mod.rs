#[allow(unused_imports)]
pub(crate) use fuyu_kernel::phone_push::{normalize_key, push_body, push_url};
use fuyu_kernel::phone_push::{
    delete_bark_key_in, has_bark_key_in, read_bark_key, send_bark_push_with_key, session_locked, user_idle_seconds,
    validate_bark_key, CREDENTIAL_SERVICE,
};

use crate::user_error::UserError;

fn credential_service() -> String {
    crate::dev_lane::service(CREDENTIAL_SERVICE)
}

#[tauri::command]
pub async fn has_bark_key() -> Result<bool, UserError> {
    let service = credential_service();
    tauri::async_runtime::spawn_blocking(move || has_bark_key_in(&service))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn save_bark_key(key: String) -> Result<(), UserError> {
    let normalized = validate_bark_key(&key)?;
    let service = credential_service();
    tauri::async_runtime::spawn_blocking(move || fuyu_kernel::phone_push::save_bark_key_in(&service, &normalized))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn delete_bark_key() -> Result<(), UserError> {
    let service = credential_service();
    tauri::async_runtime::spawn_blocking(move || delete_bark_key_in(&service))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn send_bark_push(server: String, title: String, body: String, group: String) -> Result<(), UserError> {
    let service = credential_service();
    let key = tauri::async_runtime::spawn_blocking(move || read_bark_key(&service))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    send_bark_push_with_key(
        key,
        &server,
        &title,
        &body,
        &group,
        concat!("Fuyu/", env!("CARGO_PKG_VERSION")),
        crate::system::proxy::apply_reqwest,
    )
    .await
}

#[tauri::command]
pub fn get_user_idle_seconds() -> Option<u32> {
    user_idle_seconds()
}

#[tauri::command]
pub fn is_session_locked() -> bool {
    session_locked()
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::phone_push::has_bark_key,
            crate::phone_push::save_bark_key,
            crate::phone_push::delete_bark_key,
            crate::phone_push::send_bark_push,
            crate::phone_push::is_session_locked,
            crate::phone_push::get_user_idle_seconds,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

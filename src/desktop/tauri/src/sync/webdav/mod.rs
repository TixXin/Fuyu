pub(crate) mod secret;
#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::sync::webdav::*;

use crate::user_error::UserError;

pub(crate) fn connect(raw_url: &str, username: &str, password: &str) -> Result<WebdavBackend, UserError> {
    let parsed = normalize_webdav_url(raw_url)?;
    let host = parsed.host_str().unwrap_or_default();
    let proxy = if is_local_or_private_host(host) {
        None
    } else {
        crate::system::updater::reqwest_proxy()?
    };
    WebdavBackend::new_with_options(
        raw_url,
        username,
        password,
        proxy,
        concat!("Fuyu/", env!("CARGO_PKG_VERSION")),
    )
}

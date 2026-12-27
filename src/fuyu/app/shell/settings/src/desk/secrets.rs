use std::sync::{Arc, PoisonError};

use app_kernel::Status;
use fuyu_api::Manifest;

use super::Desk;
use crate::PluginSnapshot;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretError {
    Changed,
    Busy,
    Locked,
    Full,
    Failed,
    Unavailable,
}

pub trait PluginSecrets: Send + Sync + 'static {
    fn is_kept(&self, plugin: &str, name: &str) -> Result<bool, SecretError>;

    fn keep(&self, plugin: &str, name: &str, secret: Option<&str>) -> Result<(), SecretError>;
}

fn named<'a>(manifest: &'a Manifest, key: &str) -> Option<&'a str> {
    let mut found = manifest.settings.iter().filter(|field| field.key == key);
    let field = found.next().filter(|_| found.next().is_none())?;
    field.secret_id().filter(|_| field.default.is_null())
}

impl Desk {
    pub fn secrets_ready(&self, secrets: Arc<dyn PluginSecrets>) {
        *self.secrets.lock().unwrap_or_else(PoisonError::into_inner) = Some(secrets);
    }

    fn secrets(&self) -> Option<Arc<dyn PluginSecrets>> {
        self.secrets.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn with_secret<T>(
        &self,
        expected: &PluginSnapshot,
        key: &str,
        work: impl FnOnce(&dyn PluginSecrets, &str, &str) -> Result<T, SecretError>,
    ) -> Result<T, SecretError> {
        let kernel = self.plugin_kernel().ok_or(SecretError::Unavailable)?;
        let (manifest, _) = expected.installed_parts().ok_or(SecretError::Unavailable)?;
        let plugins = kernel.plugins();
        let plugin = plugins.iter().find(|plugin| plugin.id.as_ref() == manifest.id).ok_or(SecretError::Changed)?;
        if matches!(plugin.status, Status::Updating) {
            return Err(SecretError::Busy);
        }
        if !plugin.manifest.as_ref().is_some_and(|now| Arc::ptr_eq(now, manifest)) {
            return Err(SecretError::Changed);
        }
        let name = named(manifest, key).ok_or(SecretError::Changed)?;
        work(self.secrets().ok_or(SecretError::Unavailable)?.as_ref(), &manifest.id, name)
    }

    pub(super) fn holds_secret(&self, expected: &PluginSnapshot, key: &str) -> Result<bool, SecretError> {
        self.with_secret(expected, key, |secrets, plugin, name| secrets.is_kept(plugin, name))
    }

    pub(super) fn store_secret(&self, expected: &PluginSnapshot, key: &str, secret: Option<&str>) -> Result<(), SecretError> {
        self.with_secret(expected, key, |secrets, plugin, name| secrets.keep(plugin, name, secret))
    }
}

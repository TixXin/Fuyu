use std::{path::Path, sync::Arc, time::Duration};

use fuyu_base::user_error::UserError;

use super::{
    categories::Category,
    config::SyncConfig,
    crypto::DataKey,
    lan::{host::Host, runtime::Wake},
    webdav::WebdavBackend,
};

pub trait SyncPlatform: Send + Sync {
    fn build_categories(
        &self,
        home: &Path,
        data_home: &Path,
        device_id: &str,
        config: &SyncConfig,
    ) -> Vec<Box<dyn Category>>;

    fn create_backup(&self, _data_home: &Path, _app_version: &str) -> Result<(), String> {
        Ok(())
    }

    fn wait_until_decided(&self, _timeout: Duration) {}

    fn connect_webdav(
        &self,
        url: &str,
        username: &str,
        password: &str,
    ) -> Result<WebdavBackend, UserError> {
        WebdavBackend::new(url, username, password)
    }

    fn read_webdav_password(&self) -> Result<Option<String>, UserError> {
        Ok(None)
    }

    fn save_webdav_password(&self, _secret: &str) -> Result<(), UserError> {
        Err(UserError::new(
            "sync.webdavNoStore",
            "WebDAV credential storage is unavailable.",
        ))
    }

    fn delete_webdav_password(&self) -> Result<(), UserError> {
        Ok(())
    }

    fn has_webdav_password(&self) -> bool {
        self.read_webdav_password().ok().flatten().is_some()
    }

    fn read_data_key(&self) -> Result<Option<DataKey>, UserError> {
        Ok(None)
    }

    fn save_data_key(&self, _key: &DataKey) -> Result<(), UserError> {
        Err(UserError::new(
            "sync.keyStoreUnavailable",
            "Sync encryption key storage is unavailable.",
        ))
    }

    fn delete_data_key(&self) -> Result<(), UserError> {
        Ok(())
    }

    fn has_data_key(&self) -> bool {
        self.read_data_key().ok().flatten().is_some()
    }

    fn copy_recovery_key(&self, _key: &DataKey) -> Result<(), UserError> {
        Err(UserError::new(
            "sync.recoveryClipboard",
            "Could not copy the recovery key to the clipboard.",
        ))
    }

    fn save_recovery_key_file(&self, _key: &DataKey) -> Result<String, UserError> {
        Err(UserError::new(
            "file.noDownloads",
            "The Downloads folder was not found.",
        ))
    }

    fn start_lan(
        &self,
        home: &Path,
        device_id: &str,
        name: &str,
        wake: Wake,
    ) -> Result<Arc<Host>, UserError> {
        super::lan::runtime::start_with(
            home,
            device_id,
            name,
            "com.tixxin.fuyu.sync",
            wake,
            Arc::new(|_, _| Ok(())),
        )
    }

    fn stop_lan(&self) {
        super::lan::runtime::stop();
    }
}

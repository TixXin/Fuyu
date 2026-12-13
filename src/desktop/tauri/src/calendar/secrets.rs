use std::sync::Arc;

use keyring::{Entry, Error as KeyringError};

use fuyu_kernel::runtime::KernelHooks;

use crate::user_error::{credential, UserError};

const CREDENTIAL_SERVICE: &str = "com.tixxin.fuyu.calendar";

struct CalendarHooks;

fn entry(id: &str) -> Result<Entry, UserError> {
    Entry::new(&crate::dev_lane::service(CREDENTIAL_SERVICE), id).map_err(credential::open)
}

impl KernelHooks for CalendarHooks {
    fn apply_proxy(&self, client: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError> {
        crate::system::proxy::apply_reqwest(client)
    }

    fn read_calendar_secret(&self, id: &str) -> Result<Option<String>, UserError> {
        match entry(id)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(credential::read(error)),
        }
    }

    fn save_calendar_secret(&self, id: &str, secret: &str) -> Result<(), UserError> {
        entry(id)?.set_password(secret).map_err(credential::save)
    }

    fn delete_calendar_secret(&self, id: &str) -> Result<(), UserError> {
        match entry(id)?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(credential::delete(error)),
        }
    }
}

pub(super) fn install() {
    fuyu_kernel::calendar::host::install(Arc::new(CalendarHooks));
}

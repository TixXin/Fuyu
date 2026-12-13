use std::{path::Path, sync::Arc};

use crate::user_error::UserError;

use super::host::Host;

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::sync::lan::runtime::{host, running, stop, Running, Wake};

pub(crate) fn start(home: &Path, me: &str, name: &str, wake: Wake) -> Result<Arc<Host>, UserError> {
    let service = crate::dev_lane::service(super::super::webdav::secret::CREDENTIAL_SERVICE);
    let on_clip = Arc::new(|from: &super::peers::Peer, item: serde_json::Value| super::clip::receive(from, &item));
    fuyu_kernel::sync::lan::runtime::start_with(home, me, name, &service, wake, on_clip)
}

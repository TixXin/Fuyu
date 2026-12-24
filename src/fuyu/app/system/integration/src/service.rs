use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_integration::shell::{HideOsd, Open, Reveal, ShellIntegration as Contract};

use crate::Shell;

pub struct ShellService(pub Shell);

impl Contract for ShellService {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let owner = caller.plugin().unwrap_or("").to_owned();
            Ok(self.0.open(&owner, &request.target)?)
        })
    }

    fn reveal(&self, caller: Caller, request: Reveal) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let owner = caller.plugin().unwrap_or("").to_owned();
            Ok(self.0.reveal(&owner, &request.paths)?)
        })
    }

    fn hide_system_osd(
        &self,
        caller: Caller,
        request: HideOsd,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let owner = caller.plugin().unwrap_or("").to_owned();
            Ok(self.0.hide_system_osd(&owner, request.hidden)?)
        })
    }
}

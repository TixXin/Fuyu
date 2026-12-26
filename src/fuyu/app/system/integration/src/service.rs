use app_system_base::reply::{in_background, owner};
use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_integration::shell::{HideOsd, Open, Reveal, ShellIntegration as Contract};

use crate::{Shell, associations::Offer};

pub struct ShellService(pub Shell);

impl Contract for ShellService {
    fn url_scheme(&self, caller: Caller, scheme: String) -> BoxFuture<'_, Result<(), Failure>> {
        let shell = self.0.clone();
        in_background(move || shell.offer(caller, Offer::Scheme(scheme)))
    }

    fn file_types(&self, caller: Caller, types: Vec<String>) -> BoxFuture<'_, Result<(), Failure>> {
        let shell = self.0.clone();
        in_background(move || shell.offer(caller, Offer::Types(types)))
    }

    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<(), Failure>> {
        let (shell, who) = (self.0.clone(), owner(&caller).to_owned());
        in_background(move || shell.open(&who, &request.target))
    }

    fn reveal(&self, caller: Caller, request: Reveal) -> BoxFuture<'_, Result<(), Failure>> {
        let (shell, who) = (self.0.clone(), owner(&caller).to_owned());
        in_background(move || shell.reveal(&who, &request.paths))
    }

    fn hide_system_osd(
        &self,
        caller: Caller,
        request: HideOsd,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            Ok(self.0.hide_system_osd(owner(&caller), request.hidden)?)
        })
    }
}

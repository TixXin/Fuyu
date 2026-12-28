use app_system_base::flow::Latest;
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_net::lan::{Announce, Browse, Found, Here, Lan as Contract};

use super::Lan;

pub struct LanService(pub Lan);

fn owner(caller: &Caller) -> &str {
    caller.plugin().unwrap_or("")
}

impl LanService {
    pub fn here(&self, out: Out<Here>) -> BoxFuture<'static, Result<(), Failure>> {
        let lan = self.0.clone();
        Box::pin(async move {
            lan.watch(Latest::new(out)).await;
            Ok(())
        })
    }

    pub fn discovered(
        &self,
        caller: &Caller,
        browse: Browse,
        out: Out<Found>,
    ) -> BoxFuture<'static, Result<(), Failure>> {
        let lan = self.0.clone();
        let who = owner(caller).to_owned();
        Box::pin(async move { lan.browse(&who, browse, out).await })
    }
}

impl Contract for LanService {
    fn announce(&self, caller: Caller, announce: Announce) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.0.announce(owner(&caller), announce).await })
    }

    fn quiet(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            self.0.quiet(owner(&caller)).await;
            Ok(())
        })
    }
}

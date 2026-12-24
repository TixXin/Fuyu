use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner},
};
use fuyu_system_machine::secrets::{Get, List, Names, Remove, Secret, Secrets as Contract, Set};

use super::Secrets;

pub struct SecretsService(pub Secrets);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Contract for SecretsService {
    fn get(&self, caller: Caller, request: Get) -> Answer<'_, Secret> {
        let secrets = self.0.clone();
        in_background(move || {
            let plugin = request.plugin.as_deref();
            let value = secrets.get(owner(&caller), plugin, &request.name)?;
            Ok(Secret { value })
        })
    }

    fn set(&self, caller: Caller, request: Set) -> Answer<'_, ()> {
        let secrets = self.0.clone();
        in_background(move || secrets.set(owner(&caller), &request.name, &request.value))
    }

    fn remove(&self, caller: Caller, request: Remove) -> Answer<'_, ()> {
        let secrets = self.0.clone();
        in_background(move || secrets.remove(owner(&caller), &request.name))
    }

    fn list(&self, caller: Caller, request: List) -> Answer<'_, Names> {
        let secrets = self.0.clone();
        in_background(move || {
            let names = secrets.list(owner(&caller), request.plugin.as_deref())?;
            Ok(Names { names })
        })
    }
}

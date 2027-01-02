use app_system_base::{
    Code, Error, Result as Done,
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner},
};
use fuyu_system_machine::secrets::{Get, List, Names, Remove, Secret, Secrets as Contract, Set};

use super::{Secrets, room_for_keys};
use crate::crypto::{holds_a_key, is_key};

pub struct SecretsService(pub Secrets);

fn not_taken_over(secrets: &Secrets, caller: &str, name: &str) -> Done<()> {
    match secrets.get(&room_for_keys(caller), None, name) {
        Err(error) if error.code == Code::NotFound => Ok(()),
        _ => Err(Error::protected("that key is used through crypto/v1 now")),
    }
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Contract for SecretsService {
    fn get(&self, caller: Caller, request: Get) -> Answer<'_, Secret> {
        let secrets = self.0.clone();
        in_background(move || {
            let (caller, plugin) = (owner(&caller), request.plugin.as_deref());
            let value = secrets.get_checked(caller, plugin, &request.name, |value, other| {
                if other && holds_a_key(value) {
                    return Err(Error::protected(
                        "a private key is not read by another plugin",
                    ));
                }
                if is_key(value) {
                    not_taken_over(&secrets, caller, &request.name)?;
                }
                Ok(())
            })?;
            Ok(Secret::new(value))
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
            Ok(Names::new(names))
        })
    }
}

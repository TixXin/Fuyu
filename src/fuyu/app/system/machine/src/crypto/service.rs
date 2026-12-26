use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::owner,
};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{
    Agree, Crypto as Contract, Erase, Keep, Load, Open, Pair, Seal, Sealed, Sign,
};

use super::Crypto;

pub struct CryptoService(pub Crypto);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

fn at_once<'a, T: Send + 'a>(
    caller: &Caller,
    work: impl FnOnce(&str) -> Result<T, Failure>,
) -> Answer<'a, T> {
    Box::pin(std::future::ready(
        named(caller).and_then(|plugin| work(&plugin)),
    ))
}

fn named(caller: &Caller) -> Result<String, Failure> {
    match owner(caller) {
        "" => Err(Error::invalid("only a plugin has keys").into()),
        plugin => Ok(plugin.to_owned()),
    }
}

fn slowly<'a, T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Answer<'a, T> {
    let done = app_system_base::reply::in_background(move || Ok(work()));
    Box::pin(async move { done.await? })
}

impl Contract for CryptoService {
    fn load(&self, caller: Caller, load: Load) -> Answer<'_, Option<Pair>> {
        let plugin = match named(&caller) {
            Ok(plugin) => plugin,
            Err(failure) => return Box::pin(std::future::ready(Err(failure))),
        };
        let crypto = self.0.clone();
        let run = crypto.run(&plugin);
        slowly(move || crypto.load(&plugin, run, &load.name, load.create))
    }

    fn make(&self, caller: Caller, (): ()) -> Answer<'_, Pair> {
        at_once(&caller, |plugin| self.0.make(plugin))
    }

    fn keep(&self, caller: Caller, keep: Keep) -> Answer<'_, ()> {
        let crypto = self.0.clone();
        slowly(move || crypto.keep(&named(&caller)?, keep.key, &keep.name))
    }

    fn erase(&self, caller: Caller, erase: Erase) -> Answer<'_, ()> {
        let crypto = self.0.clone();
        slowly(move || crypto.erase(&named(&caller)?, &erase.name))
    }

    fn agree(&self, caller: Caller, agree: Agree) -> Answer<'_, Vec<u64>> {
        at_once(&caller, |plugin| self.0.agree(plugin, &agree))
    }

    fn seal(&self, caller: Caller, seal: Seal) -> Answer<'_, Sealed> {
        at_once(&caller, |plugin| self.0.seal(plugin, seal))
    }

    fn open(&self, caller: Caller, open: Open) -> Answer<'_, Bytes> {
        at_once(&caller, |plugin| self.0.open(plugin, open))
    }

    fn sign(&self, caller: Caller, sign: Sign) -> Answer<'_, Bytes> {
        at_once(&caller, |plugin| self.0.sign(plugin, &sign))
    }

    fn hold(&self, caller: Caller, keys: Vec<u64>) -> Answer<'_, ()> {
        at_once(&caller, |plugin| {
            self.0.hold(plugin, keys);
            Ok(())
        })
    }

    fn forget(&self, caller: Caller, keys: Vec<u64>) -> Answer<'_, ()> {
        at_once(&caller, |plugin| {
            self.0.forget(plugin, &keys);
            Ok(())
        })
    }
}

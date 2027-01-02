use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::owner,
};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{
    Agree, Boxed, Check, Crypto as Contract, Erase, Hmac, Input, Keep, Load, LoadSecret, Open, Opened, Pair,
    Passphrase, Seal, Sealed, Sign, Stage, Unwrap, Wrap, XOpen, XSeal,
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
    fn hash(&self, caller: Caller, input: Input) -> Answer<'_, Bytes> {
        Box::pin(self.0.digest(caller, input, None))
    }

    fn hmac(&self, caller: Caller, ask: Hmac) -> Answer<'_, Bytes> {
        Box::pin(self.0.digest(caller, ask.data, Some(ask.key)))
    }

    fn random(&self, caller: Caller, count: u32) -> Answer<'_, Bytes> {
        at_once(&caller, |_| super::digest::random(count))
    }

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
        let plugin = match named(&caller) {
            Ok(plugin) => plugin,
            Err(failure) => return Box::pin(std::future::ready(Err(failure))),
        };
        let crypto = self.0.clone();
        let run = crypto.run(&plugin);
        slowly(move || crypto.keep(&plugin, run, keep.key, &keep.name))
    }

    fn erase(&self, caller: Caller, erase: Erase) -> Answer<'_, ()> {
        let plugin = match named(&caller) {
            Ok(plugin) => plugin,
            Err(failure) => return Box::pin(std::future::ready(Err(failure))),
        };
        let crypto = self.0.clone();
        let run = crypto.run(&plugin);
        slowly(move || crypto.erase(&plugin, run, &erase.name))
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

    fn derive_passphrase(&self, caller: Caller, asked: Passphrase) -> Answer<'_, u64> {
        let plugin = match named(&caller) {
            Ok(plugin) => plugin,
            Err(failure) => return Box::pin(std::future::ready(Err(failure))),
        };
        let crypto = self.0.clone();
        let run = crypto.run(&plugin);
        slowly(move || crypto.derive_passphrase(&plugin, run, asked))
    }

    fn make_secret(&self, caller: Caller, (): ()) -> Answer<'_, u64> {
        at_once(&caller, |plugin| self.0.make_secret(plugin))
    }

    fn xchacha20_seal(&self, caller: Caller, seal: XSeal) -> Answer<'_, Boxed> {
        let plugin = match named(&caller) {
            Ok(plugin) => plugin,
            Err(failure) => return Box::pin(std::future::ready(Err(failure))),
        };
        let crypto = self.0.clone();
        let run = crypto.run(&plugin);
        slowly(move || crypto.xseal(&plugin, run, seal))
    }

    fn xchacha20_open(&self, caller: Caller, open: XOpen) -> Answer<'_, Opened> {
        let plugin = match named(&caller) {
            Ok(plugin) => plugin,
            Err(failure) => return Box::pin(std::future::ready(Err(failure))),
        };
        let crypto = self.0.clone();
        let run = crypto.run(&plugin);
        slowly(move || crypto.xopen(&plugin, run, open))
    }

    fn stage(&self, caller: Caller, stage: Stage) -> Answer<'_, u64> {
        at_once(&caller, |plugin| self.0.stage(plugin, self.0.run(plugin), stage))
    }

    fn fetch(&self, caller: Caller, job: u64) -> Answer<'_, Bytes> {
        at_once(&caller, |plugin| self.0.fetch(plugin, job))
    }

    fn wrap_secret(&self, caller: Caller, wrap: Wrap) -> Answer<'_, Boxed> {
        let asked = caller.by_user;
        at_once(&caller, |plugin| {
            if !asked {
                return Err(Error::protected("only the person can ask for this").into());
            }
            self.0.wrap(plugin, &wrap)
        })
    }

    fn unwrap_secret(&self, caller: Caller, unwrap: Unwrap) -> Answer<'_, u64> {
        at_once(&caller, |plugin| self.0.unwrap(plugin, &unwrap))
    }

    fn load_secret(&self, caller: Caller, load: LoadSecret) -> Answer<'_, Option<u64>> {
        let plugin = match named(&caller) {
            Ok(plugin) => plugin,
            Err(failure) => return Box::pin(std::future::ready(Err(failure))),
        };
        let crypto = self.0.clone();
        let run = crypto.run(&plugin);
        slowly(move || crypto.load_secret(&plugin, run, &load.name))
    }

    fn export_recovery(&self, caller: Caller, key: u64) -> Answer<'_, String> {
        let asked = caller.by_user;
        at_once(&caller, |plugin| {
            if !asked {
                return Err(Error::protected("only the person can ask for this").into());
            }
            self.0.export_recovery(plugin, key)
        })
    }

    fn import_recovery(&self, caller: Caller, text: String) -> Answer<'_, u64> {
        at_once(&caller, |plugin| self.0.import_recovery(plugin, text))
    }

    fn check_value(&self, caller: Caller, check: Check) -> Answer<'_, Bytes> {
        at_once(&caller, |plugin| self.0.check_value(plugin, &check))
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

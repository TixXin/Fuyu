use std::sync::Arc;

use app_kernel::Kernel;
use app_system_machine::{
    crypto::{Crypto, CryptoService, Hears},
    secrets::Secrets,
};
use app_system_relay::Phones;
use fuyu_system_machine::crypto::CryptoV1;

struct Ear(Phones);

impl Hears for Ear {
    fn opened(&self, plugin: &str, key: u64, peers: &[Vec<u8>], plain: &[u8]) {
        self.0.heard(plugin, key, peers, plain);
    }

    fn dropped(&self, plugin: &str, keys: &[u64]) {
        self.0.keys_dropped(plugin, keys);
    }

    fn stopped(&self, plugin: &str) {
        self.0.stopped(plugin);
    }
}

pub fn crypto(kernel: &Kernel, secrets: Secrets, phones: Phones) -> Result<(), String> {
    let crypto = Crypto::heard_by(secrets, Some(Arc::new(Ear(phones))));
    let service = Arc::new(CryptoService(crypto.clone()));
    let (released, ended) = (crypto.clone(), crypto.clone());
    kernel.system(
        "crypto",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.provide::<CryptoV1>(service);
            ctx.run_ended(move |plugin| ended.end_run(plugin));
            ctx.forget(move |plugin| crypto.purge(plugin).map_err(|error| error.to_string()));
            Ok(())
        },
    )
}

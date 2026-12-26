use std::sync::Arc;

use app_kernel::Kernel;
use app_system_machine::{
    crypto::{Crypto, CryptoService},
    secrets::Secrets,
};
use fuyu_system_machine::crypto::CryptoV1;

pub fn crypto(kernel: &Kernel, secrets: Secrets) -> Result<(), String> {
    let crypto = Crypto::new(secrets);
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

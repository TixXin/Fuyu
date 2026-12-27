use std::sync::Arc;

use app_kernel::{Kernel, KernelRef};
use app_system_machine::{
    crypto::{Crypto, CryptoService, Hears, ReadPart},
    secrets::Secrets,
};
use app_system_relay::Phones;
use fuyu_system_base::{Content, Failure, blob::{self, BlobV1, PIECE}};
use fuyu_system_data::fs::{self, FsV1};
use fuyu_system_machine::crypto::{CryptoV1, Input};

fn reader(weak: KernelRef) -> ReadPart {
    Arc::new(move |caller, input, offset| {
        let kernel = weak.upgrade();
        let input = input.clone();
        Box::pin(async move {
            let kernel = kernel.ok_or_else(|| Failure::new("gone", "host stopped"))?;
            match input {
                Input::Blob(id) => {
                    let blobs = kernel.service::<BlobV1>();
                    let size = blobs.size(caller.clone(), blob::Id::new(id)).await?;
                    let ask = blob::Read::new(id).with_offset(offset).with_length(Some(PIECE));
                    Ok((blobs.read(caller, ask).await?, size))
                }
                Input::Path(path) => {
                    let ask = fs::Read::new(path)
                        .with_offset(offset)
                        .with_length(Some(PIECE))
                        .with_blob(false);
                    let part = kernel.service::<FsV1>().read(caller, ask).await?;
                    let Content::Bytes(data) = part.content else {
                        return Err(Failure::new("bad-result", "expected file bytes"));
                    };
                    Ok((data, part.size))
                }
                Input::Bytes(_) => Err(Failure::new("bad-params", "expected a file or blob")),
            }
        })
    })
}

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
    let crypto = Crypto::heard_by(secrets, Some(Arc::new(Ear(phones))))
        .with_reader(reader(kernel.downgrade()));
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

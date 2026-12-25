use std::sync::Arc;

use app_kernel::{Kernel, Ledger as Book};
use app_system_base::{
    Error,
    blob::Blobs,
    ledger::Ledger,
    place::{DataDir, Places},
};
use app_system_data::fs::{Fs, FsService};
use fuyu_system_data::fs::FsV1;
use serde_json::Value;

use crate::places::places;

const NAME: &str = "fs";

struct Owed(Book);

impl Ledger for Owed {
    fn owed(&self, plugin: &str, what: &str) -> Option<Value> {
        self.0.owed(plugin, NAME, what)
    }

    fn owe(&self, plugin: &str, what: &str, until_off: bool, how: Value) -> Result<(), Error> {
        let owed = self.0.owe(plugin, NAME, what, until_off, how);
        owed.map_err(|error| Error::failed(error.to_string()))
    }

    fn settle(&self, plugin: &str, what: &str) -> Result<(), Error> {
        let settled = self.0.settle(plugin, NAME, what);
        settled.map_err(|error| Error::failed(error.to_string()))
    }
}

pub fn fs(kernel: &Kernel, data_dir: DataDir, blobs: Blobs) -> Result<Fs, String> {
    fs_within(kernel, places(kernel, data_dir), blobs)
}

pub fn fs_within(kernel: &Kernel, places: Places, blobs: Blobs) -> Result<Fs, String> {
    let fs = Fs::new(
        places,
        blobs,
        Arc::new(Owed(kernel.ledger())),
    );
    let service = Arc::new(FsService(fs.clone()));
    let (released, closed, undoes) = (fs.clone(), fs.clone(), fs.clone());
    kernel.system(
        NAME,
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.close_files(move |plugin| closed.release(plugin));
            ctx.undoes(move |plugin, what, how| {
                undoes
                    .put_back(plugin, what, how)
                    .map_err(|error| error.to_string())
            });
            let watched = Arc::clone(&service);
            ctx.provide::<FsV1>(service)
                .own(FsV1::changed(), move |caller, watch, out| {
                    watched.changed(caller, watch, out)
                });
            Ok(())
        },
    )?;
    Ok(fs)
}

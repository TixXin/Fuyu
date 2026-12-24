use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{
    blob::Blobs,
    place::{DataDir, Places},
};
use app_system_data::fs::{Fs, FsService};
use fuyu_system_data::fs::FsV1;

use crate::trace::tracer;

pub fn fs(kernel: &Kernel, data_dir: DataDir, blobs: Blobs) -> Result<Fs, String> {
    let fs = Fs::new(Places::new(data_dir, tracer(kernel)), blobs);
    let service = Arc::new(FsService(fs.clone()));
    let (released, closed) = (fs.clone(), fs.clone());
    kernel.system(
        "fs",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.close_files(move |plugin| closed.release(plugin));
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

use std::{path::PathBuf, sync::Arc};

use app_kernel::Kernel;
use app_system_base::{
    blob::{BlobService, Blobs},
    place::{DataDir, Places},
};
use fuyu_system_base::blob::BlobV1;

use crate::trace::tracer;

pub fn blob(kernel: &Kernel, folder: PathBuf, data_dir: DataDir) -> Result<Blobs, String> {
    let blobs = Blobs::new(folder, Places::new(data_dir, tracer(kernel)));
    let service = Arc::new(BlobService(blobs.clone()));
    let released = blobs.clone();
    kernel.system(
        "blob",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.provide::<BlobV1>(service);
            Ok(())
        },
    )?;
    Ok(blobs)
}

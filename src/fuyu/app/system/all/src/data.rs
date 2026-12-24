use std::sync::Arc;

use app_kernel::Kernel;
use app_system_data::db::{DataDir, Db, DbService};
use fuyu_system_data::db::DbV1;

use crate::trace::tracer;

pub fn data(kernel: &Kernel, data_dir: DataDir) -> Result<Db, String> {
    let grants = kernel.grants();
    let readable = Arc::new(move |plugin: &str| grants.databases(plugin));
    let db = Db::with_readable(data_dir, tracer(kernel), readable);
    let service = Arc::new(DbService(db.clone()));
    let (released, closed) = (db.clone(), db.clone());
    kernel.system(
        "db",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.close_files(move |plugin| closed.release(plugin));
            let watched = Arc::clone(&service);
            ctx.provide::<DbV1>(service)
                .own(DbV1::changed(), move |caller, watch, out| {
                    watched.changed(caller, watch, out)
                });
            Ok(())
        },
    )?;
    Ok(db)
}

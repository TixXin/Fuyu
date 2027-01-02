use std::sync::Arc;

use app_kernel::Kernel;
use app_system_data::db::{DataDir, Db, DbService};
use fuyu_system_data::db::DbV1;

use crate::trace::tracer;

pub fn data(kernel: &Kernel, data_dir: DataDir) -> Result<Db, String> {
    let db = Db::new(data_dir, tracer(kernel));
    let service = Arc::new(DbService(db.clone()));
    let (released, closed, ended) = (db.clone(), db.clone(), db.clone());
    kernel.system(
        "db",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.close_files(move |plugin| closed.release(plugin));
            ctx.run_ended(move |plugin| ended.release(plugin));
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

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use app_system_base::{Code, test_dir::TestDir};
    use fuyu_system_data::db::{MAX_OPEN, Open};

    use super::*;
    use crate::base_tests::{QuietRunner, install_quiet, kernel_with};

    #[test]
    fn db_handles_are_released_when_a_plugin_run_ends() {
        let dir = TestDir::new("system-all-db-run-ended");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .unwrap();
        let runner = Arc::new(QuietRunner::default());
        let kernel = kernel_with(&dir, &runtime, runner.clone());
        let root = dir.path().join("data");
        let data_dir: DataDir = Arc::new(move |owner| root.join(owner));
        let db = data(&kernel, data_dir).unwrap();
        install_quiet(&dir, &runtime, &kernel, "@a/notes");

        for _ in 0..MAX_OPEN {
            db.open("@a/notes", &Open::new(":memory:".into())).unwrap();
        }
        assert_eq!(
            db.open("@a/notes", &Open::new(":memory:".into()))
                .unwrap_err()
                .code,
            Code::Busy
        );

        runner.lose_process();
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if db.open("@a/notes", &Open::new(":memory:".into())).is_ok() {
                break;
            }
            assert!(
                Instant::now() < until,
                "db handles were not released on run_ended"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

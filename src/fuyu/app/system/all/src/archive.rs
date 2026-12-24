use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::place::{DataDir, Places};
use app_system_data::archive::ArchiveService;
use fuyu_system_data::archive::ArchiveV1;

use crate::trace::tracer;

pub fn archive(kernel: &Kernel, data_dir: DataDir) -> Result<(), String> {
    let service = Arc::new(ArchiveService::new(Places::new(data_dir, tracer(kernel))));
    kernel.system(
        "archive",
        |_| {},
        move |ctx| {
            ctx.provide::<ArchiveV1>(service);
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use app_system_base::{flow::Heard, path::to_slash, test_dir::TestDir};
    use fuyu_system_base::Caller;
    use fuyu_system_data::archive::Create;

    use super::*;
    use crate::base_tests::kernel;

    #[test]
    fn packing_registers_once_and_answers_through_the_kernel() {
        let dir = TestDir::new("system-all-archive");
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let kernel = kernel(&dir, &runtime);
        let data = dir.join("data");
        let data_dir: DataDir = Arc::new(move |plugin: &str| data.join(plugin));
        archive(&kernel, data_dir.clone()).expect("registered");
        let again = archive(&kernel, data_dir).expect_err("registered twice");
        assert!(again.ends_with("is already there"), "{again}");
        std::fs::write(dir.join("note.txt"), b"one").expect("a file");
        let to = dir.join("note.zip");
        let request = Create {
            paths: vec![to_slash(&dir.join("note.txt"))],
            to: to_slash(&to),
        };
        let heard = Heard::default();
        runtime
            .block_on(kernel.service::<ArchiveV1>().create(
                Caller::of(&Arc::from("@a/first")),
                request,
                heard.out(),
            ))
            .expect("packed");
        assert!(to.is_file());
        assert_eq!(heard.take().last().expect("progress")["files"], 1);
    }
}

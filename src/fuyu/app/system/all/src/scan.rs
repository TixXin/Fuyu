use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{
    blob::Blobs,
    place::{DataDir, Places},
};
use app_system_data::scan::{Scan, ScanService};
use fuyu_system_data::scan::ScanV1;

use crate::trace::tracer;

pub fn scan(kernel: &Kernel, data_dir: DataDir, blobs: Blobs) -> Result<Scan, String> {
    let scan = Scan::new(Places::new(data_dir, tracer(kernel)), blobs);
    let service = Arc::new(ScanService(scan.clone()));
    let released = scan.clone();
    kernel.system(
        "scan",
        move |plugin| released.release(plugin),
        move |ctx| {
            let followed = Arc::clone(&service);
            ctx.provide::<ScanV1>(service)
                .own(ScanV1::tail(), move |caller, tail, out| {
                    followed.tail(caller, tail, out)
                });
            Ok(())
        },
    )?;
    Ok(scan)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_system_base::{blob::Blobs, place::Places, test_dir::TestDir, trace::silent};
    use fuyu_system_base::Caller;
    use fuyu_system_data::text::{TextV1, Texts};

    use crate::base_tests::kernel;

    #[test]
    fn scan_text_and_the_http_server_register_once() {
        let dir = TestDir::new("system-all-m2");
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let kernel = kernel(&dir, &runtime);
        let data = dir.join("data");
        let data_dir: super::DataDir = Arc::new(move |owner: &str| data.join(owner));
        let places = Places::new(data_dir.clone(), silent());
        let blobs = Blobs::new(dir.join("spill"), places);
        for first in [true, false] {
            let scanned = super::scan(&kernel, data_dir.clone(), blobs.clone());
            let spelled = crate::text(&kernel);
            let served = crate::http_server(&kernel, blobs.clone(), 0);
            assert_eq!(scanned.is_ok(), first);
            assert_eq!(spelled.is_ok(), first);
            assert_eq!(served.is_ok(), first);
        }
        let texts = Texts {
            texts: vec!["浮屿".into()],
        };
        let caller = Caller::of(&Arc::from("@a/first"));
        let spelled = runtime.block_on(kernel.service::<TextV1>().pinyin(caller, texts));
        assert_eq!(spelled.expect("spelled")[0].full, "fuyu");
    }
}

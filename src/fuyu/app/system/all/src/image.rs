use std::{
    io::{BufWriter, Write},
    sync::Arc,
};

use app_kernel::Kernel;
use app_system_base::{
    blob::Blobs,
    place::DataDir,
};
use app_system_image::{ImageService, Loader, OcrService, Pictures, Reader};
use fuyu_system_image::{image::ImageV1, ocr::OcrV1};

use crate::{places::places, trace::tracer};

pub fn run_ocr() -> bool {
    let answer = app_system_image::ocr::read_picture();
    let mut out = BufWriter::new(std::io::stdout().lock());
    serde_json::to_writer(&mut out, &answer).is_ok() && out.flush().is_ok()
}

pub fn image(kernel: &Kernel, data_dir: DataDir, blobs: Blobs) -> Result<(), String> {
    let loader = Loader::new(places(kernel, data_dir.clone()), blobs);
    let pictures = Pictures::new(loader.clone(), data_dir, tracer(kernel));
    let pictures = Arc::new(ImageService(Arc::new(pictures)));
    let release_pictures = Arc::clone(&pictures);
    let reader = Arc::new(OcrService(Arc::new(Reader::new(loader))));
    let release_reader = Arc::clone(&reader.0);
    kernel.system(
        "image",
        move |plugin| {
            release_pictures.release(plugin);
            release_reader.release(plugin);
        },
        move |ctx| {
            ctx.provide::<ImageV1>(pictures);
            ctx.provide::<OcrV1>(reader);
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use app_system_base::test_dir::TestDir;
    use fuyu_system_base::Caller;
    use fuyu_system_image::{
        Bytes, Source,
        image::{Format, Probe},
        ocr::Look,
    };

    use super::*;
    use crate::{base_tests::kernel, blob};

    #[test]
    fn pictures_and_text_recognition_register_once_and_answer() {
        let dir = TestDir::new("system-all-image");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .expect("a runtime");
        let kernel = kernel(&dir, &runtime);
        let root = dir.path().join("data");
        let folder = root.clone();
        let data_dir: DataDir = Arc::new(move |plugin: &str| folder.join(plugin));
        let blobs = blob(&kernel, root.join("blobs"), data_dir.clone()).expect("blobs");
        image(&kernel, data_dir.clone(), blobs.clone()).expect("registered");
        let again = image(&kernel, data_dir, blobs).expect_err("registered twice");
        assert!(again.ends_with("is already there"), "{again}");
        let gif = b"GIF89a\x02\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff\x2c\x00\x00\x00\x00\x02\x00\x01\x00\x00\x02\x02\x44\x0a\x00\x3b";
        let source = Source::Bytes(Bytes(gif.to_vec()));
        let info = runtime
            .block_on(kernel.service::<ImageV1>().info(
                Caller::default(),
                Probe {
                    source: source.clone(),
                },
            ))
            .expect("info");
        assert_eq!((info.width, info.height, info.format), (2, 1, Format::Gif));
        let codes = runtime
            .block_on(kernel.service::<OcrV1>().read_qr(
                Caller::default(),
                Look {
                    source,
                    region: None,
                },
            ))
            .expect("read");
        assert!(codes.codes.is_empty());
    }
}

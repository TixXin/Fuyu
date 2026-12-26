use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Blob, Id};
use fuyu_system_data::fs::{At, Fs, Remove};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format, Image, Output, Probe, Run};

use crate::book::{IMAGE_FOLDER, Shared, lock};

const MAX_BYTES: u64 = 25 * 1024 * 1024;

pub struct Keeper {
    pub book: Shared,
    pub image: Arc<dyn Image>,
    pub fs: Arc<dyn Fs>,
}

impl Keeper {
    pub async fn keep(&self, source: Source, now: i64) -> Result<String, Failure> {
        let info = self.image.info(Caller::default(), Probe::new(source.clone())).await?;
        if info.size > MAX_BYTES {
            return Err(Failure::new(Failure::BAD_PARAMS, "the picture is larger than 25 MB"));
        }
        self.fs.create_dir(Caller::default(), At::new(IMAGE_FOLDER.to_owned())).await?;
        let (name, target) = {
            let mut book = lock(&self.book);
            let name = format!("{}.png", book.new_id(now));
            (name.clone(), format!("{}/{name}", book.image_folder()))
        };
        let run = Run::new(source)
            .with_steps(Vec::new())
            .with_format(Some(Format::Png))
            .with_quality(None)
            .with_output(Output::File(format!("{IMAGE_FOLDER}/{name}")));
        self.image.run(Caller::default(), run).await?;
        Ok(target)
    }

    pub async fn give_up(&self, path: String) -> Result<(), Failure> {
        self.fs.remove(Caller::default(), Remove::new(path).with_recursive(false).with_permanent(false)).await
    }

    pub async fn keep_all(self, blob: Arc<dyn Blob>, ids: Vec<u64>, now: i64) -> (Vec<String>, bool) {
        let mut paths = Vec::new();
        let mut failed = false;
        for id in ids {
            match self.keep(Source::Blob(id), now).await {
                Ok(path) => paths.push(path),
                Err(failure) => {
                    eprintln!("a pasted picture could not be stored: {failure}");
                    failed = true;
                }
            }
            let _ = blob.release(Caller::default(), Id::new(id)).await;
        }
        (paths, failed)
    }
}

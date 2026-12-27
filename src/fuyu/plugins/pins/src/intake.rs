use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Blob, Id};
use fuyu_system_capture::screen::Point;
use fuyu_system_data::fs::{At, Fs};
use fuyu_system_image::image::{Format, Image, Output, Run, Step};
use fuyu_system_image::{Bytes, Source};
use fuyu_system_input::clipboard::{Clipboard, Data, Kind, Read};
use serde::de::{Deserialize, IntoDeserializer, value};

#[derive(Debug, Clone)]
pub struct Added {
    pub n: u64,
    pub file: String,
    pub at: Option<Point>,
}

pub const FOLDER: &str = "pins";

pub fn file_name(n: u64, rev: u32) -> String {
    format!("{FOLDER}/pin-{n}-{rev}.png")
}

pub fn parse_file_name(name: &str) -> Option<(u64, u32)> {
    let (n, rev) = name.strip_prefix("pin-")?.strip_suffix(".png")?.split_once('-')?;
    Some((n.parse().ok()?, rev.parse().ok()?))
}

pub async fn make(image: &dyn Image, source: Source, steps: Vec<Step>, to: String) -> Result<(), Failure> {
    let run = Run::new(source).with_steps(steps).with_format(Some(Format::Png)).with_quality(None).with_output(Output::File(to));
    image.run(Caller::default(), run).await.map(drop)
}

pub async fn copy_in(fs: &dyn Fs, image: &dyn Image, source: Source, n: u64, at: Option<Point>) -> Result<Added, Failure> {
    fs.create_dir(Caller::default(), At::new(FOLDER.to_owned())).await?;
    let file = file_name(n, 0);
    make(image, source, Vec::new(), file.clone()).await?;
    Ok(Added { n, file, at })
}

pub async fn from_clipboard(
    clipboard: Arc<dyn Clipboard>,
    blob: Arc<dyn Blob>,
    fs: Arc<dyn Fs>,
    image: Arc<dyn Image>,
    n: u64,
) -> Result<Option<Added>, Failure> {
    let read = Read::new().with_kinds(vec![Kind::Image]);
    let current = clipboard.read(Caller::default(), read).await?;
    let (source, held) = match current.content.image {
        None => return Ok(None),
        Some(Data::Blob(id)) => (Source::Blob(id), Some(id)),
        Some(Data::Path(path)) => (Source::Path(path), None),
        Some(Data::Inline(text)) => {
            let bytes = Bytes::deserialize(text.into_deserializer())
                .map_err(|error: value::Error| Failure::new(Failure::BAD_PARAMS, error.to_string()))?;
            (Source::Bytes(bytes), None)
        }
    };
    let added = copy_in(&*fs, &*image, source, n, None).await;
    if let Some(id) = held
        && let Err(failure) = blob.release(Caller::default(), Id::new(id)).await
    {
        eprintln!("the copied picture was not let go: {}", failure.code);
    }
    added.map(Some)
}

use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Cursor, Read, Seek},
    path::PathBuf,
    sync::Arc,
    time::SystemTime,
};

use app_system_base::{
    Error, Result,
    blob::Blobs,
    place::{self, Places},
    trace::Touch,
};
use fuyu_system_image::{MAX_DECODED, Source, image::Format};
use image::{
    DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits, RgbaImage,
    metadata::Orientation,
};

pub(crate) const MAX_STORED: u64 = MAX_DECODED + 1024 * 1024;

struct Held(Arc<Vec<u8>>);

impl AsRef<[u8]> for Held {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Debug, Clone)]
pub struct Stamp {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Clone)]
pub struct Loader {
    places: Places,
    blobs: Blobs,
}

impl Loader {
    pub fn new(places: Places, blobs: Blobs) -> Self {
        Self { places, blobs }
    }

    pub(crate) fn places(&self) -> &Places {
        &self.places
    }

    pub(crate) fn blobs(&self) -> &Blobs {
        &self.blobs
    }

    pub(crate) fn file(&self, owner: &str, written: &str) -> Result<Stamp> {
        let path = self.places.follow(owner, written, Touch::Read)?.path;
        let found = fs::metadata(&path).map_err(|error| place::failed(&path, &error))?;
        if !found.is_file() {
            return Err(Error::invalid(format!("{} is not a file", path.display())));
        }
        Ok(Stamp {
            size: found.len(),
            modified: found.modified().ok(),
            path,
        })
    }

    pub(crate) fn bytes(&self, owner: &str, source: &Source) -> Result<Arc<Vec<u8>>> {
        match source {
            Source::Bytes(bytes) => Ok(Arc::new(bytes.0.clone())),
            Source::Blob(id) => {
                stored(self.blobs.size(owner, *id)?)?;
                self.blobs.bytes(owner, *id)
            }
            Source::Path(path) => read(&self.file(owner, path)?).map(Arc::new),
        }
    }

    pub(crate) fn picture(&self, owner: &str, source: &Source) -> Result<RgbaImage> {
        decode(&self.bytes(owner, source)?)
    }
}

pub(crate) fn read(file: &Stamp) -> Result<Vec<u8>> {
    stored(file.size)?;
    let failed = |error: io::Error| place::failed(&file.path, &error);
    let mut bytes = Vec::with_capacity(file.size as usize);
    File::open(&file.path)
        .map_err(failed)?
        .take(MAX_STORED + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    stored(bytes.len() as u64)?;
    Ok(bytes)
}

fn stored(size: u64) -> Result<()> {
    if size > MAX_STORED {
        return Err(too_large());
    }
    Ok(())
}

fn too_large() -> Error {
    Error::invalid(format!(
        "the picture is too large: it may decode to at most {MAX_DECODED} bytes"
    ))
}

pub(crate) fn check_size(width: u64, height: u64) -> Result<()> {
    if width == 0 || height == 0 {
        return Err(Error::invalid("the picture would be empty"));
    }
    let bytes = width.checked_mul(height).and_then(|all| all.checked_mul(4));
    if bytes.is_none_or(|bytes| bytes > MAX_DECODED) {
        return Err(too_large());
    }
    Ok(())
}

fn refused(error: ImageError) -> Error {
    match error {
        ImageError::Limits(_) => too_large(),
        ImageError::Unsupported(_) => {
            Error::invalid("that is not a PNG, JPEG, WebP, GIF or BMP picture")
        }
        ImageError::IoError(error) => Error::damaged(format!("the picture is cut short: {error}")),
        error => Error::damaged(format!("the picture could not be read: {error}")),
    }
}

fn format_of(found: Option<ImageFormat>) -> Result<Format> {
    match found {
        Some(ImageFormat::Png) => Ok(Format::Png),
        Some(ImageFormat::Jpeg) => Ok(Format::Jpeg),
        Some(ImageFormat::WebP) => Ok(Format::Webp),
        Some(ImageFormat::Gif) => Ok(Format::Gif),
        Some(ImageFormat::Bmp) => Ok(Format::Bmp),
        _ => Err(Error::invalid(
            "that is not a PNG, JPEG, WebP, GIF or BMP picture",
        )),
    }
}

fn open<R: BufRead + Seek + 'static>(input: R) -> Result<(impl ImageDecoder, Format, Orientation)> {
    let mut reader = ImageReader::new(input)
        .with_guessed_format()
        .map_err(|error| Error::failed(error.to_string()))?;
    let format = format_of(reader.format())?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODED * 2);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(refused)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Ok((decoder, format, orientation))
}

fn swaps_sides(orientation: Orientation) -> bool {
    matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    )
}

fn probe<R: BufRead + Seek + 'static>(input: R) -> Result<(u32, u32, Format)> {
    let (decoder, format, orientation) = open(input)?;
    let (width, height) = decoder.dimensions();
    Ok(if swaps_sides(orientation) {
        (height, width, format)
    } else {
        (width, height, format)
    })
}

pub(crate) fn probe_bytes(bytes: Arc<Vec<u8>>) -> Result<(u32, u32, Format)> {
    probe(Cursor::new(Held(bytes)))
}

pub(crate) fn probe_file(file: &Stamp) -> Result<(u32, u32, Format)> {
    let input = File::open(&file.path).map_err(|error| place::failed(&file.path, &error))?;
    probe(BufReader::new(input))
}

pub(crate) fn decode_raw(bytes: Arc<Vec<u8>>) -> Result<(DynamicImage, Orientation)> {
    let (decoder, _, orientation) = open(Cursor::new(Held(bytes)))?;
    let (width, height) = decoder.dimensions();
    check_size(width.into(), height.into())?;
    if decoder.total_bytes() > MAX_DECODED * 2 {
        return Err(too_large());
    }
    let picture = DynamicImage::from_decoder(decoder).map_err(refused)?;
    Ok((picture, orientation))
}

pub(crate) fn decode(bytes: &Arc<Vec<u8>>) -> Result<RgbaImage> {
    let (mut picture, orientation) = decode_raw(Arc::clone(bytes))?;
    picture.apply_orientation(orientation);
    Ok(picture.into_rgba8())
}

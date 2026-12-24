use std::{
    fs,
    io::{self, BufWriter},
    path::{Path, PathBuf},
};

use app_kit::image_annotate::Picture;
use app_shell_ui::PinSource;
use app_system_base::{Error, Result, place, replace};
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageError, ImageReader,
    codecs::png::PngEncoder, metadata::Orientation,
};

fn failed(path: &Path, error: ImageError) -> Error {
    match error {
        ImageError::IoError(error) => place::failed(path, &error),
        error => Error::invalid(format!("{}: {error}", path.display())),
    }
}

fn decoder(path: &Path) -> Result<(impl ImageDecoder, Orientation)> {
    let reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|error| place::failed(path, &error))?;
    let mut decoder = reader.into_decoder().map_err(|error| failed(path, error))?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Ok((decoder, orientation))
}

pub fn measure(path: &Path) -> Result<(u32, u32)> {
    let (decoder, orientation) = decoder(path)?;
    let (width, height) = decoder.dimensions();
    let turned = matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    if width == 0 || height == 0 {
        return Err(Error::invalid(format!(
            "{} is an empty picture",
            path.display()
        )));
    }
    Ok(if turned {
        (height, width)
    } else {
        (width, height)
    })
}

fn read(path: &Path) -> Result<DynamicImage> {
    let (decoder, orientation) = decoder(path)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|error| failed(path, error))?;
    picture.apply_orientation(orientation);
    Ok(picture)
}

pub struct FileSource(pub PathBuf);

impl PinSource for FileSource {
    fn decode(&self, width: u32, height: u32) -> Option<Picture> {
        let whole = read(&self.0)
            .inspect_err(|error| log::warn!("a pinned picture could not be read: {error:?}"))
            .ok()?
            .into_rgba8();
        let sized = if whole.dimensions() == (width, height) {
            whole
        } else {
            image::imageops::thumbnail(&whole, width, height)
        };
        Picture::new(width, height, sized.into_raw())
    }
}

pub fn write(path: &Path, picture: &Picture) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    replace::whole(path, false, |file| {
        PngEncoder::new(BufWriter::new(file))
            .write_image(
                &picture.rgba(),
                picture.width(),
                picture.height(),
                ExtendedColorType::Rgba8,
            )
            .map_err(io::Error::other)
    })
}

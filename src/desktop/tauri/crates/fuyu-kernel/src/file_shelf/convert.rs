use image::{
    codecs::{jpeg::JpegEncoder, webp::WebPEncoder},
    metadata::Orientation,
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, ImageResult, Limits,
};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Cursor},
    path::{Path, PathBuf},
    time::SystemTime,
};
use chrono::{Datelike, Timelike};
use zip::{write::SimpleFileOptions, CompressionMethod, DateTime, ZipWriter};

const CONVERTIBLE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];
const DEFAULT_JPEG_QUALITY: u8 = 85;
const MAX_CONVERT_BYTES: u64 = 50 * 1024 * 1024;
const MAX_ZIP_FILES: usize = 2_000;
const MAX_ZIP_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ZIP_DEPTH: usize = 32;
const MAX_NAME_ATTEMPTS: usize = 9_999;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetImageFormat {
    Png,
    Jpg,
    Webp,
}

impl TargetImageFormat {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "png" => Ok(Self::Png),
            "jpg" | "jpeg" => Ok(Self::Jpg),
            "webp" => Ok(Self::Webp),
            _ => Err(format!("Unsupported target image format: {raw}")),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::Webp => "webp",
        }
    }
}

pub fn normalize_jpeg_quality(quality: Option<u8>) -> u8 {
    quality.unwrap_or(DEFAULT_JPEG_QUALITY).clamp(1, 100)
}

pub fn is_convertible_image(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|ext| CONVERTIBLE_EXTENSIONS.contains(&ext.as_str()))
}

pub fn composite_rgba_on_white(rgba: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    for pixel in rgba.as_chunks::<4>().0 {
        let alpha = u16::from(pixel[3]);
        let inv = 255 - alpha;
        let blend = |channel: u8| ((u16::from(channel) * alpha + 255 * inv + 127) / 255) as u8;
        rgb.push(blend(pixel[0]));
        rgb.push(blend(pixel[1]));
        rgb.push(blend(pixel[2]));
    }
    rgb
}

fn sanitize_stem(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        "output".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn create_unique_file(dir: &Path, stem: &str, ext: &str) -> Result<(PathBuf, File), String> {
    let base = sanitize_stem(stem);
    for attempt in 0..=MAX_NAME_ATTEMPTS {
        let file_name = if attempt == 0 {
            format!("{base}.{ext}")
        } else {
            format!("{base} ({attempt}).{ext}")
        };
        let candidate = dir.join(file_name);
        match OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "Failed to create output file {}: {error}",
                    candidate.display()
                ));
            }
        }
    }
    Err("Could not find an available output filename.".to_string())
}

pub fn default_zip_stem(sources: &[PathBuf]) -> String {
    if sources.len() != 1 {
        return "archive".to_string();
    }
    let path = &sources[0];
    let is_dir = fs::metadata(path).map(|meta| meta.is_dir()).unwrap_or(false);
    let raw = if is_dir {
        path.file_name()
    } else {
        path.file_stem().or_else(|| path.file_name())
    };
    raw.map(|value| value.to_string_lossy().into_owned())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "archive".to_string())
}

pub fn unique_zip_entry_name(
    name: &str,
    is_dir: bool,
    used: &mut HashSet<String>,
) -> String {
    let clean = name.replace(['/', '\\'], "_");
    let base = if clean.is_empty() {
        "item".to_string()
    } else {
        clean
    };
    if used.insert(base.to_ascii_lowercase()) {
        return base;
    }
    let (stem, ext) = if is_dir {
        (base.as_str(), None)
    } else {
        split_name(&base)
    };
    for index in 1..=MAX_NAME_ATTEMPTS {
        let candidate = match ext {
            Some(ext) => format!("{stem} ({index}).{ext}"),
            None => format!("{stem} ({index})"),
        };
        if used.insert(candidate.to_ascii_lowercase()) {
            return candidate;
        }
    }
    base
}

fn split_name(name: &str) -> (&str, Option<&str>) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => (&name[..dot], Some(&name[dot + 1..])),
        _ => (name, None),
    }
}

fn encode_image(
    image: &DynamicImage,
    format: TargetImageFormat,
    quality: u8,
) -> Result<Vec<u8>, String> {
    match format {
        TargetImageFormat::Png => {
            let mut out = Cursor::new(Vec::new());
            image
                .write_to(&mut out, ImageFormat::Png)
                .map_err(|error| format!("Failed to encode PNG image: {error}"))?;
            Ok(out.into_inner())
        }
        TargetImageFormat::Jpg => {
            let rgba = image.to_rgba8();
            let rgb = composite_rgba_on_white(rgba.as_raw());
            let mut out = Vec::new();
            JpegEncoder::new_with_quality(&mut out, quality)
                .write_image(&rgb, rgba.width(), rgba.height(), ExtendedColorType::Rgb8)
                .map_err(|error| format!("Failed to encode JPG image: {error}"))?;
            Ok(out)
        }
        TargetImageFormat::Webp => {
            let rgba = image.to_rgba8();
            let mut out = Vec::new();
            WebPEncoder::new_lossless(&mut out)
                .write_image(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                    ExtendedColorType::Rgba8,
                )
                .map_err(|error| format!("Failed to encode WebP image: {error}"))?;
            Ok(out)
        }
    }
}

pub(super) fn decode_with_orientation(path: &Path) -> ImageResult<(DynamicImage, Orientation)> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let mut limits = Limits::default();
    limits.reserve(decoder.total_bytes())?;
    decoder.set_limits(limits)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Ok((DynamicImage::from_decoder(decoder)?, orientation))
}

pub fn convert_image_file(
    source: &Path,
    format: TargetImageFormat,
    quality: Option<u8>,
) -> Result<PathBuf, String> {
    if !is_convertible_image(source) {
        return Err("This file format cannot be converted.".to_string());
    }
    let metadata = fs::metadata(source)
        .map_err(|error| format!("Failed to read {}: {error}", source.display()))?;
    if !metadata.is_file() {
        return Err("Only image files can be converted.".to_string());
    }
    if metadata.len() > MAX_CONVERT_BYTES {
        return Err("This image is too large to convert (50 MB limit).".to_string());
    }
    let parent = source
        .parent()
        .ok_or_else(|| "Could not resolve the source folder.".to_string())?;
    let stem = source
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".to_string());
    let (mut decoded, orientation) = decode_with_orientation(source)
        .map_err(|error| format!("Failed to decode {}: {error}", source.display()))?;
    decoded.apply_orientation(orientation);
    let bytes = encode_image(&decoded, format, normalize_jpeg_quality(quality))?;
    let (dest, mut file) = create_unique_file(parent, &stem, format.extension())?;
    if let Err(error) = io::Write::write_all(&mut file, &bytes) {
        drop(file);
        let _ = fs::remove_file(&dest);
        return Err(format!("Failed to write {}: {error}", dest.display()));
    }
    Ok(dest)
}

struct ZipPackState {
    files: usize,
    dirs: usize,
    total_bytes: u64,
    dest_canonical: Option<PathBuf>,
    left_out: Vec<String>,
}

impl ZipPackState {
    fn is_dest(&self, path: &Path) -> bool {
        let Some(dest) = &self.dest_canonical else {
            return false;
        };
        fs::canonicalize(path).map(|resolved| resolved == *dest).unwrap_or(false)
    }

    fn record_file(&mut self, bytes: u64) -> Result<(), String> {
        if self.files >= MAX_ZIP_FILES {
            return Err(format!("Too many files to archive (limit {MAX_ZIP_FILES})."));
        }
        let next_bytes = self.total_bytes.saturating_add(bytes);
        if next_bytes > MAX_ZIP_TOTAL_BYTES {
            return Err("Selected files exceed the 512 MB ZIP archive limit.".to_string());
        }
        self.files += 1;
        self.total_bytes = next_bytes;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedZip {
    pub path: PathBuf,
    pub left_out: Vec<String>,
}

pub fn pack_paths_to_zip(sources: &[PathBuf]) -> Result<PackedZip, String> {
    if sources.is_empty() {
        return Err("No files selected to archive.".to_string());
    }
    let out_dir = sources
        .iter()
        .find(|path| fs::symlink_metadata(path).is_ok())
        .and_then(|path| path.parent())
        .ok_or_else(|| "No readable files were found to archive.".to_string())?;
    let stem = default_zip_stem(sources);
    let (dest, file) = create_unique_file(out_dir, &stem, "zip")?;
    match write_zip_entries(file, &dest, sources) {
        Ok(left_out) => Ok(PackedZip { path: dest, left_out }),
        Err(error) => {
            let _ = fs::remove_file(&dest);
            Err(error)
        }
    }
}

fn write_zip_entries(file: File, dest: &Path, sources: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut writer = ZipWriter::new(file);
    let mut state = ZipPackState {
        files: 0,
        dirs: 0,
        total_bytes: 0,
        dest_canonical: fs::canonicalize(dest).ok(),
        left_out: Vec::new(),
    };
    let mut used_top = HashSet::new();
    for source in sources {
        let raw_name = source
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "item".to_string());
        let Ok(meta) = fs::symlink_metadata(source) else {
            state.left_out.push(raw_name);
            continue;
        };
        if state.is_dest(source) {
            continue;
        }
        let entry_name = unique_zip_entry_name(&raw_name, meta.is_dir(), &mut used_top);
        append(&mut writer, source, &entry_name, &meta, &mut state, 0)?;
    }
    if state.files == 0 && state.dirs == 0 {
        return Err("No readable files were found to archive.".to_string());
    }
    writer
        .finish()
        .map_err(|error| format!("Failed to finalize ZIP archive: {error}"))?;
    Ok(state.left_out)
}

fn append(
    writer: &mut ZipWriter<File>,
    source: &Path,
    entry_name: &str,
    meta: &fs::Metadata,
    state: &mut ZipPackState,
    depth: usize,
) -> Result<(), String> {
    if meta.file_type().is_symlink() {
        append_link(writer, source, entry_name, meta, state)
    } else if meta.is_dir() {
        append_dir(writer, source, entry_name, meta, state, depth)
    } else if meta.is_file() {
        append_file(writer, source, entry_name, meta, state)
    } else {
        state.left_out.push(entry_name.to_string());
        Ok(())
    }
}

fn entry_options(meta: &fs::Metadata) -> SimpleFileOptions {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    match meta.modified().ok().and_then(entry_time) {
        Some(time) => options.last_modified_time(time),
        None => options,
    }
}

fn entry_time(modified: SystemTime) -> Option<DateTime> {
    let local = chrono::DateTime::<chrono::Local>::from(modified);
    let part = |value: u32| u8::try_from(value).ok();
    DateTime::from_date_and_time(
        u16::try_from(local.year()).ok()?,
        part(local.month())?,
        part(local.day())?,
        part(local.hour())?,
        part(local.minute())?,
        part(local.second())?,
    )
    .ok()
}

#[cfg(unix)]
fn with_permissions(options: SimpleFileOptions, meta: &fs::Metadata) -> SimpleFileOptions {
    use std::os::unix::fs::PermissionsExt;
    options.unix_permissions(meta.permissions().mode())
}

#[cfg(not(unix))]
fn with_permissions(options: SimpleFileOptions, _meta: &fs::Metadata) -> SimpleFileOptions {
    options
}

#[cfg(unix)]
fn link_target(source: &Path) -> Option<String> {
    fs::read_link(source).ok()?.to_str().map(str::to_string)
}

#[cfg(not(unix))]
fn link_target(_source: &Path) -> Option<String> {
    None
}

fn append_link(
    writer: &mut ZipWriter<File>,
    source: &Path,
    entry_name: &str,
    meta: &fs::Metadata,
    state: &mut ZipPackState,
) -> Result<(), String> {
    let Some(target) = link_target(source) else {
        state.left_out.push(entry_name.to_string());
        return Ok(());
    };
    state.record_file(0)?;
    writer
        .add_symlink(entry_name, target, entry_options(meta))
        .map_err(|error| format!("Failed to add {entry_name} to ZIP: {error}"))
}

fn append_file(
    writer: &mut ZipWriter<File>,
    source: &Path,
    entry_name: &str,
    meta: &fs::Metadata,
    state: &mut ZipPackState,
) -> Result<(), String> {
    let Ok(mut input) = File::open(source) else {
        state.left_out.push(entry_name.to_string());
        return Ok(());
    };
    state.record_file(meta.len())?;
    writer
        .start_file(entry_name, with_permissions(entry_options(meta), meta))
        .map_err(|error| format!("Failed to add {entry_name} to ZIP: {error}"))?;
    io::copy(&mut input, writer)
        .map_err(|error| format!("Failed to write {entry_name} to ZIP: {error}"))?;
    Ok(())
}

fn append_dir(
    writer: &mut ZipWriter<File>,
    dir: &Path,
    prefix: &str,
    meta: &fs::Metadata,
    state: &mut ZipPackState,
    depth: usize,
) -> Result<(), String> {
    if depth >= MAX_ZIP_DEPTH {
        return Err("Folder nesting is too deep to archive.".to_string());
    }
    let Ok(entries) = fs::read_dir(dir) else {
        state.left_out.push(format!("{prefix}/"));
        return Ok(());
    };
    let mut children = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => children.push(entry.path()),
            Err(_) => state.left_out.push(format!("{prefix}/…")),
        }
    }
    children.sort();
    let before = state.files + state.dirs;
    for child in children {
        let Some(name) = child.file_name() else {
            continue;
        };
        let child_name = format!("{prefix}/{}", name.to_string_lossy());
        let Ok(meta) = fs::symlink_metadata(&child) else {
            state.left_out.push(child_name);
            continue;
        };
        if !state.is_dest(&child) {
            append(writer, &child, &child_name, &meta, state, depth + 1)?;
        }
    }
    if state.files + state.dirs == before {
        writer
            .add_directory(format!("{prefix}/"), entry_options(meta))
            .map_err(|error| format!("Failed to add folder {prefix} to ZIP: {error}"))?;
        state.dirs += 1;
    }
    Ok(())
}

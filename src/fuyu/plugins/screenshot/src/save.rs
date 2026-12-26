pub use fuyu_contracts_capture::screenshots::BAD_FOLDER;
use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Blob, Save};
use fuyu_system_data::fs::{At, Fs, Stat, State};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Format, Image, Made, Output, Run};

use crate::history::{Pool, Reservation};

const DEFAULT_TEMPLATE: &str = "Fuyu_{date}_{time}";
const MAX_CHARS: usize = 120;
const MAX_FOLDER_CHARS: usize = 1024;
const MOST_COPIES: u32 = 999;
const SEPARATORS: [char; 3] = ['_', '-', ' '];
const RESERVED: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
const JPEG_QUALITY: u8 = 90;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    pub app: String,
    pub title: String,
}

#[derive(Clone, Debug, Default)]
pub struct Wanted {
    pub folder: String,
    pub folder_name: String,
    pub format: String,
    pub template: String,
    pub local_ms: u64,
    pub origin: Origin,
}

pub fn civil(local_ms: u64) -> (String, String) {
    let seconds = local_ms / 1000;
    let (days, of_day) = (seconds / 86_400, seconds % 86_400);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    let date = format!("{year:04}-{month:02}-{day:02}");
    let time = format!("{:02}-{:02}-{:02}", of_day / 3600, of_day % 3600 / 60, of_day % 60);
    (date, time)
}

fn fill(template: &str, local_ms: u64, origin: &Origin) -> String {
    let (date, time) = civil(local_ms);
    let text = template.replace("{date}", &date).replace("{time}", &time).replace("{app}", &origin.app).replace("{title}", &origin.title);
    let mut stem = String::new();
    for c in text.chars() {
        let c = if c.is_whitespace() { ' ' } else { c };
        if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
            continue;
        }
        if SEPARATORS.contains(&c) && stem.ends_with(c) {
            continue;
        }
        stem.push(c);
    }
    let edge = |c: char| SEPARATORS.contains(&c) || c == '.';
    let cut: String = stem.trim_matches(edge).chars().take(MAX_CHARS).collect();
    let stem = cut.trim_end_matches(edge).to_owned();
    let base = stem.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let numbered = (base.starts_with("COM") || base.starts_with("LPT")) && base.len() == 4 && base.ends_with(|c: char| c.is_ascii_digit());
    if RESERVED.contains(&base.as_str()) || numbered { format!("{stem}_") } else { stem }
}

pub fn stem(template: &str, local_ms: u64, origin: &Origin) -> String {
    let template = Some(template.trim()).filter(|template| !template.is_empty()).unwrap_or(DEFAULT_TEMPLATE);
    let filled = fill(template, local_ms, origin);
    if filled.is_empty() { fill(DEFAULT_TEMPLATE, local_ms, origin) } else { filled }
}

pub fn numbered(stem: &str, copy: u32, extension: &str) -> String {
    let number = if copy == 1 { String::new() } else { format!("_{copy}") };
    format!("{stem}{number}.{extension}")
}

fn is_full_folder(path: &str) -> bool {
    let bytes = path.as_bytes();
    let drive = bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'/' | b'\\');
    let rooted = path.starts_with('/') || path.starts_with(r"\\");
    let climbs = path.split(['/', '\\']).any(|part| part == "..");
    (drive || rooted) && !climbs && path.chars().count() <= MAX_FOLDER_CHARS
}

pub(crate) async fn folder(fs: &dyn Fs, wanted: &Wanted) -> Result<String, Failure> {
    let chosen = wanted.folder.trim();
    let folder = if chosen.is_empty() {
        let pictures = fs.known_dirs(Caller::default(), ()).await?.pictures;
        let pictures = pictures.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "there is no pictures folder"))?;
        format!("{}/{}", pictures.trim_end_matches(['/', '\\']), wanted.folder_name)
    } else {
        chosen.to_owned()
    };
    if !is_full_folder(&folder) {
        return Err(Failure::new(BAD_FOLDER, "the folder is not a full path"));
    }
    Ok(folder.replace('\\', "/").trim_end_matches('/').to_owned())
}

async fn free_path(fs: &dyn Fs, folder: &str, stem: &str, extension: &str, reserved: Option<&Pool>) -> Result<(String, Option<Reservation>), Failure> {
    for copy in 1..=MOST_COPIES {
        let path = format!("{folder}/{}", numbered(stem, copy, extension));
        let guard = match reserved {
            Some(pool) => match pool.try_reserve(&path) {
                Some(guard) => Some(guard),
                None => continue,
            },
            None => None,
        };
        let states = fs.stat(Caller::default(), Stat::new(vec![path.clone()])).await?;
        match states.first().map(|status| status.state) {
            Some(State::Missing) => return Ok((path, guard)),
            Some(State::Present) => {}
            _ => return Err(Failure::new(Failure::NOT_FOUND, "the folder does not answer")),
        }
    }
    Err(Failure::new(Failure::BAD_PARAMS, "too many files with this name"))
}

fn chosen_format(wanted: &str) -> (Format, &'static str, Option<u8>) {
    match wanted {
        "jpeg" => (Format::Jpeg, "jpg", Some(JPEG_QUALITY)),
        "webp" => (Format::Webp, "webp", None),
        _ => (Format::Png, "png", None),
    }
}

pub async fn to_folder(fs: &dyn Fs, image: &dyn Image, blobs: &dyn Blob, blob: u64, wanted: &Wanted) -> Result<String, Failure> {
    let folder = folder(fs, wanted).await?;
    fs.create_dir(Caller::default(), At::new(folder.clone())).await?;
    let (format, extension, quality) = chosen_format(&wanted.format);
    let (path, _guard) = free_path(fs, &folder, &stem(&wanted.template, wanted.local_ms, &wanted.origin), extension, None).await?;
    if format == Format::Png {
        drop(blobs.save(Caller::default(), Save::new(blob, path.clone())).await?);
    } else {
        let run = Run::new(Source::Blob(blob)).with_steps(Vec::new()).with_format(Some(format)).with_quality(quality).with_output(Output::File(path.clone()));
        image.run(Caller::default(), run).await?;
    }
    Ok(path)
}

pub(crate) async fn source_to_folder(
    fs: &dyn Fs,
    image: &dyn Image,
    source: Source,
    reserved: &Pool,
    wanted: &Wanted,
) -> Result<(String, Made), Failure> {
    let folder = folder(fs, wanted).await?;
    fs.create_dir(Caller::default(), At::new(folder.clone())).await?;
    let (format, extension, quality) = chosen_format(&wanted.format);
    let (path, _guard) = free_path(fs, &folder, &stem(&wanted.template, wanted.local_ms, &wanted.origin), extension, Some(reserved)).await?;
    let run = Run::new(source).with_steps(Vec::new()).with_format(Some(format)).with_quality(quality).with_output(Output::File(path.clone()));
    let made = image.run(Caller::default(), run).await?;
    Ok((path, made))
}

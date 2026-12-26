use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{At, Fs, Stat, State};
use fuyu_system_image::Source;
use fuyu_system_image::image::Image;

use crate::intake;

const MOST_COPIES: u32 = 999;

pub struct Own {
    pub source: String,
    pub folder_name: String,
    pub local_ms: u64,
}

fn civil(local_ms: u64) -> (String, String) {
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

async fn free_path(fs: &dyn Fs, folder: &str, stem: &str) -> Result<String, Failure> {
    for copy in 1..=MOST_COPIES {
        let number = if copy == 1 { String::new() } else { format!("_{copy}") };
        let path = format!("{folder}/{stem}{number}.png");
        let states = fs.stat(Caller::default(), Stat { paths: vec![path.clone()] }).await?;
        match states.first().map(|status| status.state) {
            Some(State::Missing) => return Ok(path),
            Some(State::Present) => {}
            _ => return Err(Failure::new(Failure::NOT_FOUND, "the folder does not answer")),
        }
    }
    Err(Failure::new(Failure::BAD_PARAMS, "too many files with this name"))
}

pub async fn save(fs: &dyn Fs, image: &dyn Image, own: Own) -> Result<String, Failure> {
    let pictures = fs.known_dirs(Caller::default(), ()).await?.pictures;
    let pictures = pictures.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "there is no pictures folder"))?;
    let folder = format!("{}/{}", pictures.trim_end_matches(['/', '\\']), own.folder_name);
    fs.create_dir(Caller::default(), At { path: folder.clone() }).await?;
    let (date, time) = civil(own.local_ms);
    let path = free_path(fs, &folder, &format!("Fuyu_{date}_{time}")).await?;
    intake::make(image, Source::Path(own.source), Vec::new(), path.clone()).await?;
    Ok(path)
}

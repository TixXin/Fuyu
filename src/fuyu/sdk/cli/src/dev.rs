use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::{Failed, Options, build};

const LOOK_EVERY: Duration = Duration::from_millis(500);
const WATCHED: [&str; 4] = ["Cargo.toml", "src", "text", "assets"];

pub fn stamp(dir: &Path) -> (u64, Option<SystemTime>) {
    WATCHED.iter().fold((0, None), |seen, name| visit(&dir.join(name), seen))
}

fn visit(path: &Path, (count, newest): (u64, Option<SystemTime>)) -> (u64, Option<SystemTime>) {
    let Ok(metadata) = std::fs::metadata(path) else { return (count, newest) };
    if metadata.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else { return (count, newest) };
        return entries.flatten().fold((count, newest), |seen, entry| visit(&entry.path(), seen));
    }
    (count + 1, newest.max(metadata.modified().ok()))
}

pub fn dev(options: &Options) -> Result<(), Failed> {
    let mut built = None;
    loop {
        let now = stamp(&options.dir);
        if built != Some(now) {
            built = Some(now);
            match build(options) {
                Ok(done) => println!("编好了 / built: {}（{} 字节 / bytes）", done.folder.display(), done.wasm_bytes),
                Err(failed) => eprintln!("{failed}"),
            }
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

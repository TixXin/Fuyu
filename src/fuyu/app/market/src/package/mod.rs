mod entries;
mod rules;
pub(crate) mod signed;

use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

use app_kernel::{Kernel, Patience};

use entries::Archive;
pub use signed::Vouched;

use crate::market::sign::{Key, sha256};

pub const FILE_LIMIT: u64 = 20 << 20;
pub const WHOLE_LIMIT: u64 = 100 << 20;
pub const FILES_LIMIT: usize = 5000;
const HEAD: u64 = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    TooLarge(&'static str),
    Damaged(&'static str),
    Unsupported(&'static str),
    Name { name: String, why: &'static str },
    Program(String),
    Disk(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge(what) => write!(f, "the package is too large: {what}"),
            Self::Damaged(what) => write!(f, "the package is damaged: {what}"),
            Self::Unsupported(what) => {
                write!(f, "the package uses something that is not allowed: {what}")
            }
            Self::Name { name, why } => write!(f, "{name:?} is not allowed in a package: {why}"),
            Self::Program(name) => {
                write!(f, "{name:?} is a program, and a package may not carry one")
            }
            Self::Disk(error) => f.write_str(error),
        }
    }
}

impl std::error::Error for Refused {}

impl From<io::Error> for Refused {
    fn from(error: io::Error) -> Self {
        Self::Disk(error.to_string())
    }
}

fn whole(from: impl Read) -> Result<Vec<u8>, Refused> {
    let mut bytes = Vec::new();
    from.take(FILE_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(Refused::TooLarge("the file itself"));
    }
    Ok(bytes)
}

fn look_over(folder: &Path) -> Result<(), Refused> {
    let special = |name: String| Refused::Name {
        name,
        why: "it is a link or a special file",
    };
    let mut taken = rules::Taken::default();
    let (mut files, mut size) = (0, 0);
    let mut left = vec![(folder.to_owned(), String::new())];
    while let Some((place, inside)) = left.pop() {
        for entry in fs::read_dir(place)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or(Refused::Unsupported("a file name that is not UTF-8"))?;
            let name = format!("{inside}{name}");
            rules::name(&name)?;
            files += 1;
            if files > FILES_LIMIT {
                return Err(Refused::TooLarge("the number of files"));
            }
            let about = fs::symlink_metadata(entry.path())?;
            if about.is_dir() {
                let name = name + "/";
                taken.add(&name)?;
                left.push((entry.path(), name));
                continue;
            }
            if !about.is_file() {
                return Err(special(name));
            }
            taken.add(&name)?;
            size += about.len();
            if size > WHOLE_LIMIT {
                return Err(Refused::TooLarge("everything in it together"));
            }
            let mut head = Vec::new();
            fs::File::open(entry.path())?
                .take(HEAD)
                .read_to_end(&mut head)?;
            if rules::is_program(&name, &head) {
                return Err(Refused::Program(name));
            }
        }
    }
    Ok(())
}

pub fn unpack(file: &Path, to: &Path) -> Result<(), Refused> {
    unpack_for(file, to, &[]).map(drop)
}

pub fn unpack_for(file: &Path, to: &Path, market: &[Key]) -> Result<Option<Vouched>, Refused> {
    let bytes = whole(fs::File::open(file)?)?;
    unpack_bytes(&bytes, to, market)
}

pub(crate) fn unpack_bytes(bytes: &[u8], to: &Path, market: &[Key]) -> Result<Option<Vouched>, Refused> {
    let archive = Archive::read(bytes)?;
    let mut taken = rules::Taken::default();
    let mut whole = 0;
    for entry in &archive.entries {
        rules::name(&entry.name)?;
        taken.add(&entry.name)?;
        whole += u64::from(entry.size);
        if whole > WHOLE_LIMIT {
            return Err(Refused::TooLarge("everything in it together"));
        }
    }
    let mut made = BTreeSet::new();
    let (mut sums, mut signature) = (Vec::new(), None);
    for entry in archive.entries.iter().filter(|entry| !entry.folder) {
        let mut content = Vec::with_capacity(entry.size as usize);
        archive.pour::<Refused>(entry, &mut content)?;
        if rules::is_program(&entry.name, &content) {
            return Err(Refused::Program(entry.name.clone()));
        }
        let place = to.join(&entry.name);
        if let Some(folder) = place.parent()
            && made.insert(folder.to_owned())
        {
            fs::create_dir_all(folder)?;
        }
        if !market.is_empty() {
            sums.push((entry.name.clone(), sha256(&content)));
        }
        fs::write(place, &content)?;
        if entry.name == signed::FILE {
            signature = Some(content);
        }
    }
    Ok(signature.and_then(|file| signed::by_the_market(&file, &signed::digest(&sums), market)))
}

pub async fn install(
    kernel: &Kernel,
    from: PathBuf,
    patience: Patience,
) -> Result<Arc<str>, String> {
    if from.is_dir() {
        let folder = from.clone();
        tokio::task::spawn_blocking(move || look_over(&folder))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|refused| refused.to_string())?;
        return kernel.install(from, false, patience).await;
    }
    let work = move || {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        unpack(&from, folder.path()).map_err(|refused| refused.to_string())?;
        Ok::<_, String>(folder)
    };
    let folder = tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())??;
    kernel
        .install(folder.path().to_owned(), false, patience)
        .await
}

#[cfg(test)]
mod tests;

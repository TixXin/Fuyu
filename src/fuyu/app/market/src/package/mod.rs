mod entries;
mod rules;

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use app_kernel::{Kernel, Patience};

use entries::Archive;

pub const FILE_LIMIT: u64 = 20 << 20;
pub const WHOLE_LIMIT: u64 = 100 << 20;
pub const FILES_LIMIT: usize = 5000;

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

pub fn unpack(file: &Path, to: &Path) -> Result<(), Refused> {
    if fs::metadata(file)?.len() > FILE_LIMIT {
        return Err(Refused::TooLarge("the file itself"));
    }
    let bytes = fs::read(file)?;
    let archive = Archive::read(&bytes)?;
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
    for entry in archive.entries.iter().filter(|entry| !entry.folder) {
        let content = archive.content(entry)?;
        if rules::is_program(&entry.name, &content) {
            return Err(Refused::Program(entry.name.clone()));
        }
        let place = to.join(&entry.name);
        if let Some(folder) = place.parent()
            && made.insert(folder.to_owned())
        {
            fs::create_dir_all(folder)?;
        }
        fs::write(place, content)?;
    }
    Ok(())
}

pub async fn install(
    kernel: &Kernel,
    from: PathBuf,
    patience: Patience,
) -> Result<Arc<str>, String> {
    if from.is_dir() {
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

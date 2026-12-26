use std::{
    collections::BTreeMap,
    fs::{self, Metadata},
    path::PathBuf,
    sync::atomic::AtomicBool,
};

use app_system_base::{Error, Result};

use super::{LeftOut, Limits, go_on, name::Taken};

pub(super) struct Source {
    pub(super) name: Option<String>,
    pub(super) path: PathBuf,
}

pub(super) struct Item {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) found: Metadata,
}

#[derive(Default)]
pub(super) struct Plan {
    pub(super) items: Vec<Item>,
    pub(super) files: u32,
    pub(super) bytes: u64,
    pub(super) left_out: LeftOut,
}

struct Gathering<'a> {
    plan: Plan,
    folders: usize,
    limits: Limits,
    cancel: &'a AtomicBool,
}

pub(super) fn gather(sources: Vec<Source>, limits: Limits, cancel: &AtomicBool) -> Result<Plan> {
    let mut taken = Taken::default();
    let mut gathering = Gathering {
        plan: Plan::default(),
        folders: 0,
        limits,
        cancel,
    };
    for source in sources {
        go_on(cancel)?;
        let Some(name) = source.name else {
            return Err(Error::invalid(format!(
                "{} is a whole drive",
                source.path.display()
            )));
        };
        match fs::metadata(&source.path) {
            Ok(found) => {
                let name = taken.free(name, found.is_dir());
                gathering.reserve(&name, &found, 0)?;
                gathering.add(source.path, name, found, 0)?;
            }
            Err(_) => gathering.plan.left_out.add(name),
        }
    }
    if gathering.plan.items.is_empty() {
        return Err(Error::not_found("none of these can be read"));
    }
    Ok(gathering.plan)
}

impl Gathering<'_> {
    fn add(&mut self, path: PathBuf, name: String, found: Metadata, depth: usize) -> Result<()> {
        if found.is_dir() {
            self.folder(path, name, found, depth)
        } else if found.is_file() {
            self.plan.items.push(Item { path, name, found });
            Ok(())
        } else {
            self.plan.left_out.add(name);
            Ok(())
        }
    }

    fn reserve(&mut self, name: &str, found: &Metadata, depth: usize) -> Result<()> {
        if found.is_dir() {
            self.folders += 1;
            if depth >= self.limits.depth || self.folders > self.limits.folders {
                return Err(Error::invalid(format!(
                    "{name} is too deep or has too many folders"
                )));
            }
            return Ok(());
        }
        if !found.is_file() {
            return Ok(());
        }
        if self.plan.files as usize == self.limits.files {
            return Err(Error::invalid(format!(
                "one archive takes at most {} files",
                self.limits.files
            )));
        }
        let bytes = self.plan.bytes.saturating_add(found.len());
        if bytes > self.limits.bytes {
            return Err(too_big(self.limits.bytes));
        }
        self.plan.files += 1;
        self.plan.bytes = bytes;
        Ok(())
    }

    fn folder(&mut self, path: PathBuf, name: String, found: Metadata, depth: usize) -> Result<()> {
        let Ok(listed) = fs::read_dir(&path) else {
            self.plan.left_out.add(format!("{name}/"));
            return Ok(());
        };
        let mut inside = BTreeMap::new();
        for entry in listed {
            go_on(self.cancel)?;
            let Ok(entry) = entry else {
                self.plan.left_out.add(format!("{name}/…"));
                continue;
            };
            let file_name = entry.file_name();
            let child = format!("{name}/{}", file_name.to_string_lossy());
            match entry.metadata() {
                Ok(inner) if (inner.is_file() || inner.is_dir()) && !mounted(&found, &inner) => {
                    self.reserve(&child, &inner, depth + 1)?;
                    inside.insert(file_name, (child, inner));
                }
                _ => self.plan.left_out.add(child),
            }
        }
        let before = self.plan.items.len();
        for (file_name, (child, inner)) in inside {
            go_on(self.cancel)?;
            self.add(path.join(file_name), child, inner, depth + 1)?;
        }
        if self.plan.items.len() == before {
            self.plan.items.push(Item { path, name, found });
        }
        Ok(())
    }
}

pub(super) fn too_big(limit: u64) -> Error {
    Error::invalid(format!(
        "one archive takes at most {} MB",
        limit / (1024 * 1024)
    ))
}

#[cfg(unix)]
fn mounted(above: &Metadata, inner: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    above.dev() != inner.dev()
}

#[cfg(not(unix))]
fn mounted(_: &Metadata, _: &Metadata) -> bool {
    false
}

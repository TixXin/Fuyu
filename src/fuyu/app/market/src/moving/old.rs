use std::{fs, path::PathBuf};

use super::{
    Moves, RECORD, Record, Trouble, at, drop_empty, hold, unchanged,
    places::{overlap, parts, takes},
};
use crate::backup::{files, names::is_sound, scan::{leads_through_a_link, scan_for}};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Old {
    pub folder: PathBuf,
    pub bytes: u64,
}

impl Moves<'_> {
    fn record(&self) -> Option<Record> {
        files::read(&self.data.join(RECORD)).ok().flatten()
    }

    pub fn old(&self) -> Option<Old> {
        let record = self.record().filter(|record| record.from.is_dir())?;
        Some(Old {
            bytes: record.files.iter().map(|file| file.size).sum(),
            folder: record.from,
        })
    }

    pub fn delete_old(&self) -> Result<usize, Trouble> {
        let Some(record) = self.record() else {
            return Ok(0);
        };
        let from = &record.from;
        if self.is_fixed || !self.points_to(self.data) {
            return Err(Trouble::Fixed);
        }
        if !from.is_absolute() || overlap(from, self.data) {
            return Err(Trouble::Overlaps);
        }
        let found = fs::symlink_metadata(from).map_err(at(from))?;
        if !found.is_dir() || found.is_symlink() || parts(from) != record.real {
            return Err(Trouble::Linked);
        }
        let held = hold(from)?;
        let copies = scan_for(self.data, &takes).map_err(at(self.data))?;
        let mut left = 0;
        let mut removed = Vec::new();
        for file in &record.files {
            let path = from.join(&file.path);
            let is_ours = is_sound(&file.path)
                && takes(&file.path)
                && !leads_through_a_link(from, &file.path)?;
            if is_ours && !files::is_there(&path)? {
                continue;
            }
            let is_as_it_was = is_ours
                && copies.files.contains_key(&file.path)
                && unchanged(from, file)
                && unchanged(self.data, file);
            if !is_as_it_was || files::remove(&path).is_err() {
                left += 1;
            } else {
                removed.push(&file.path);
            }
        }
        drop_empty(from, removed.into_iter());
        drop(held);
        if left == 0 {
            let path = self.data.join(RECORD);
            files::remove(&path).map_err(at(&path))?;
        }
        Ok(left)
    }
}

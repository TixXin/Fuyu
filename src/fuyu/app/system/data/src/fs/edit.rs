use std::{fs, io::Write, path::Path};

use app_system_base::{
    Error, Result,
    path::{from_slash, to_slash},
    place, replace,
    reply::Call,
    trace::Touch,
};
use fuyu_system_data::fs::{
    Edit, Lasts,
    owed::{After, Owed},
};
use serde_json::Value;

use super::Fs;

const MAX_TEXT: u64 = 16 << 20;

fn broken(path: &Path, error: impl std::fmt::Display) -> Error {
    Error::invalid(format!("{}: {error}", path.display()))
}

fn text_of(path: &Path) -> Result<Option<String>> {
    replace::refuse_link(path)?;
    let size = match fs::metadata(path) {
        Ok(found) => found.len(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            #[cfg(target_os = "macos")]
            if super::mac::is_icloud_placeholder(path) {
                return Err(Error::unreachable(format!(
                    "{} has not been downloaded from iCloud yet",
                    path.display()
                )));
            }
            return Ok(None);
        }
        Err(error) => return Err(place::failed(path, &error)),
    };
    if size > MAX_TEXT {
        return Err(broken(path, "it is too big to edit"));
    }
    let bytes =
        replace::retrying(|| fs::read(path)).map_err(|error| place::failed(path, &error))?;
    let text = String::from_utf8(bytes).map_err(|_| broken(path, "it is not UTF-8"))?;
    Ok(Some(text))
}

fn outdated(path: &Path) -> Error {
    Error::busy(format!("{} changed after it was read", path.display()))
}

pub(super) fn write(path: &Path, text: &str, from: Option<&str>, call: &Call) -> Result<()> {
    let mut changed = false;
    let written = replace::publish(path, false, true, call, |file| {
        for chunk in text.as_bytes().chunks(64 * 1024) {
            call.check_io()?;
            file.write_all(chunk)?;
        }
        let Some(from) = from else { return Ok(()) };
        replace::reach_disk(file)?;
        changed = !text_of(path).is_ok_and(|now| now.as_deref().unwrap_or_default() == from);
        if changed { Err(std::io::ErrorKind::ResourceBusy.into()) } else { Ok(()) }
    });
    written.map_err(|error| if changed { outdated(path) } else { place::failed(path, &error) })
}

impl Fs {
    pub fn edit(&self, owner: &str, request: &Edit) -> Result<()> {
        let path = self.writable(owner, &request.path)?.path;
        let _one_at_a_time = self.editing();
        self.call.check()?;
        let now = text_of(&path)?;
        if let Some(from) = &request.from
            && now.as_deref().unwrap_or_default() != from
        {
            return Err(outdated(&path));
        }
        let above = path.parent().filter(|above| !above.is_dir());
        let what = to_slash(&path);
        let ledger = &self.inner.ledger;
        let earlier = ledger.owed(owner, &what);
        let known: Option<Owed> = match &earlier {
            Some(how) => {
                serde_json::from_value(how.clone()).map_err(|error| broken(&path, error))?
            }
            None => None,
        };
        let was_until_off = known
            .as_ref()
            .is_some_and(|old| old.lasts() == Lasts::UntilOff);
        let owed = Owed::after(known, now.as_deref(), above.is_some(), request)
            .map_err(|error| broken(&path, error))?;
        let until_off = owed.lasts() == Lasts::UntilOff;
        let mut how = serde_json::to_value(&owed).map_err(|error| broken(&path, error))?;
        how["revision"] = format!("{}-{}", app_system_base::clock::wall_ms(), self.number()).into();
        self.call.check()?;
        ledger.owe(owner, &what, until_off, how)?;
        let written = self.call.check().and_then(|()| {
            if let Some(above) = above {
                fs::create_dir_all(above).map_err(|error| place::failed(&path, &error))?;
            }
            write(&path, &request.content, request.from.as_deref(), &self.call)
        });
        if written.is_err() {
            match earlier {
                Some(how) => ledger.owe(owner, &what, was_until_off, how)?,
                None => ledger.settle(owner, &what)?,
            }
        }
        written
    }

    pub fn undo(&self, owner: &str, path: &str) -> Result<bool> {
        let places = &self.inner.places;
        let what = to_slash(&places.reach(owner, path, Touch::Write)?.path);
        let _one_at_a_time = self.editing();
        self.call.check()?;
        let Some(how) = self.inner.ledger.owed(owner, &what) else {
            return Ok(false);
        };
        self.restore(owner, &what, &how)?;
        if self.inner.ledger.owed(owner, &what).as_ref() == Some(&how) {
            self.inner.ledger.settle(owner, &what)?;
        }
        Ok(true)
    }

    pub fn put_back(&self, owner: &str, what: &str, how: &Value) -> Result<()> {
        let _one_at_a_time = self.editing();
        if self.inner.ledger.owed(owner, what).as_ref() != Some(how) {
            return Ok(());
        }
        self.restore(owner, what, how)
    }

    fn restore(&self, owner: &str, what: &str, how: &Value) -> Result<()> {
        let path = from_slash(what);
        self.inner.places.may_change(owner, &path)?;
        let owed: Owed =
            serde_json::from_value(how.clone()).map_err(|error| broken(&path, error))?;
        self.call.check()?;
        let Some(now) = text_of(&path)? else {
            return Ok(());
        };
        match owed.undo(&now).map_err(|error| broken(&path, error))? {
            After::Leave => Ok(()),
            After::Write(text) => write(&path, &text, None, &self.call),
            After::Remove { folder } => {
                replace::retrying(|| {
                    self.call.check_io()?;
                    fs::remove_file(&path)
                })
                .map_err(|error| place::failed(&path, &error))?;
                if let Some(above) = path
                    .parent()
                    .filter(|_| folder && self.call.check().is_ok())
                {
                    let _ = fs::remove_dir(above);
                }
                Ok(())
            }
        }
    }
}

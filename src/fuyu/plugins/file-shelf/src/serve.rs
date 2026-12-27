use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use fuyu_contracts_clipboard::shelf::{self, Add, Added, Entry, MAX_PATHS, State};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};

use crate::Act;
use crate::item::{Item, tidy};
use crate::services::Fs;
use crate::shelf::Shared;
use crate::work::look;

pub struct Server {
    pub shelf: Shared,
    pub fs: Arc<dyn Fs>,
    pub handle: Handle<Act>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

pub async fn put(shelf: &Shared, fs: &dyn Fs, paths: Vec<String>) -> Result<(Added, Vec<Item>), Failure> {
    if paths.len() > MAX_PATHS {
        return Err(Failure::new(Failure::BAD_PARAMS, format!("at most {MAX_PATHS} paths")));
    }
    let (mut good, mut refused) = (Vec::new(), Vec::new());
    for path in paths {
        match tidy(&path) {
            Some(path) => good.push(path),
            None => refused.push(path),
        }
    }
    let looked = look(fs, good).await?;
    let (missing, found): (Vec<_>, Vec<_>) = looked.into_iter().partition(|one| one.state == State::Missing);
    refused.extend(missing.into_iter().map(|one| one.path));
    let put = shelf.lock().put(found, now());
    Ok((Added::new().with_ids(put.ids).with_refused(refused), put.pushed_out))
}

impl shelf::FileShelf for Server {
    fn list(&self, _caller: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Entry>, Failure>> {
        let entries = self.shelf.lock().items.iter().map(Item::entry).collect();
        Box::pin(async move { Ok(entries) })
    }

    fn add(&self, _caller: Caller, request: Add) -> BoxFuture<'_, Result<Added, Failure>> {
        Box::pin(async move {
            let (added, pushed_out) = put(&self.shelf, &*self.fs, request.paths).await?;
            if !added.ids.is_empty() {
                self.handle.post(Act::Touched(pushed_out));
            }
            Ok(added)
        })
    }
}

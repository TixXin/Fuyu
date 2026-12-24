mod gather;
mod name;
mod pack;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use app_system_base::{Error, Result, oneshot, place::Places, reply::owner, trace::Touch};
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_data::archive::{
    Archive as Contract, Create, MAX_BYTES, MAX_DEPTH, MAX_FILES, MAX_NAMED, Progress,
};

#[derive(Clone, Copy)]
struct Limits {
    files: usize,
    folders: usize,
    bytes: u64,
    depth: usize,
}

const LIMITS: Limits = Limits {
    files: MAX_FILES,
    folders: 10 * MAX_FILES,
    bytes: MAX_BYTES,
    depth: MAX_DEPTH,
};

#[derive(Default)]
struct LeftOut {
    names: Vec<String>,
    count: u32,
}

impl LeftOut {
    fn add(&mut self, name: String) {
        self.count = self.count.saturating_add(1);
        if self.names.len() < MAX_NAMED {
            self.names.push(name);
        }
    }
}

struct Cancel(Arc<AtomicBool>);

impl Drop for Cancel {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

fn go_on(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::SeqCst) {
        return Err(Error::failed("nobody waits for the archive any more"));
    }
    Ok(())
}

pub struct ArchiveService(Places);

impl ArchiveService {
    pub fn new(places: Places) -> Self {
        Self(places)
    }
}

fn create(
    places: &Places,
    owner: &str,
    request: &Create,
    cancel: &AtomicBool,
    send: impl FnMut(Progress) -> Result<()>,
) -> Result<()> {
    if request.paths.is_empty() {
        return Err(Error::invalid("there is nothing to pack"));
    }
    let to = places.reach(owner, &request.to, Touch::Write)?.path;
    pack::free(&to)?;
    let mut sources = Vec::new();
    for written in &request.paths {
        go_on(cancel)?;
        sources.push(gather::Source {
            name: name::of(written),
            path: places.follow(owner, written, Touch::Read)?.path,
        });
    }
    let plan = gather::gather(sources, LIMITS, cancel)?;
    pack::pack(&to, plan, LIMITS.bytes, cancel, send)
}

impl Contract for ArchiveService {
    fn create(
        &self,
        caller: Caller,
        request: Create,
        out: Out<Progress>,
    ) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        let (places, who) = (self.0.clone(), owner(&caller).to_owned());
        Box::pin(async move {
            let cancel = Cancel(Arc::default());
            let flag = Arc::clone(&cancel.0);
            let (give, take) = oneshot::channel();
            thread::Builder::new()
                .name("fuyu-archive".into())
                .spawn(move || {
                    give.send(create(&places, &who, &request, &flag, |progress| {
                        out.send(&progress)
                            .map_err(|failure| Error::failed(failure.message))
                    }));
                })
                .map_err(|error| Failure::from(Error::failed(error.to_string())))?;
            let done = take
                .await
                .unwrap_or_else(|| Err(Error::failed("the archive was not finished")));
            Ok(done?)
        })
    }
}

#[cfg(test)]
mod tests;

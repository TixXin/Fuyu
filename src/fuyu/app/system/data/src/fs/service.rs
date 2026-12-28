use std::time::Duration;

use app_system_base::{Result, flow::Flow, reply::owner};
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_data::fs::{
    At, Changed, Contents, Edit, Fs as Contract, KnownDirs, Listing, Put, Read, Remove, Rename,
    Stat, Status, Transfer, TransferProgress, Watch,
};

use super::Fs;

const BUDGET: Duration = Duration::from_secs(60);
const TRANSFER_BUDGET: Duration = Duration::from_secs(14400);

pub struct FsService(pub Fs);

type Answer<'a, T> = BoxFuture<'a, std::result::Result<T, Failure>>;

impl FsService {
    pub fn changed(&self, caller: Caller, watch: Watch, out: Out<Changed>) -> Flow {
        self.0.watch(owner(&caller), watch, out)
    }

    fn run<T: Send + 'static>(
        &self,
        caller: &Caller,
        work: impl FnOnce(Fs, &str) -> Result<T> + Send + 'static,
    ) -> Answer<'_, T> {
        let (fs, who) = (self.0.clone(), owner(caller).to_owned());
        self.0.inner.calls.run(owner(caller), BUDGET, move |call| {
            work(Fs { call, ..fs }, &who)
        })
    }
}

impl Contract for FsService {
    fn read(&self, caller: Caller, request: Read) -> Answer<'_, Contents> {
        self.run(&caller, move |fs, who| fs.read(who, &request))
    }

    fn write(&self, caller: Caller, request: Put) -> Answer<'_, ()> {
        self.run(&caller, move |fs, who| fs.write(who, request))
    }

    fn edit(&self, caller: Caller, request: Edit) -> Answer<'_, ()> {
        self.run(&caller, move |fs, who| fs.edit(who, &request))
    }

    fn undo(&self, caller: Caller, request: At) -> Answer<'_, bool> {
        self.run(&caller, move |fs, who| fs.undo(who, &request.path))
    }

    fn append(&self, caller: Caller, request: Put) -> Answer<'_, ()> {
        self.run(&caller, move |fs, who| fs.append(who, request))
    }

    fn list(&self, caller: Caller, request: At) -> Answer<'_, Listing> {
        self.run(&caller, move |fs, who| fs.list(who, &request.path))
    }

    fn stat(&self, caller: Caller, request: Stat) -> Answer<'_, Vec<Status>> {
        self.run(&caller, move |fs, who| fs.stat(who, &request.paths))
    }

    fn create_dir(&self, caller: Caller, request: At) -> Answer<'_, ()> {
        self.run(&caller, move |fs, who| fs.create_dir(who, &request.path))
    }

    fn rename(&self, caller: Caller, request: Rename) -> Answer<'_, ()> {
        self.run(&caller, move |fs, who| fs.rename(who, &request))
    }

    fn transfer(
        &self,
        caller: Caller,
        request: Transfer,
        out: Out<TransferProgress>,
    ) -> Answer<'_, ()> {
        let (fs, who) = (self.0.clone(), owner(&caller).to_owned());
        self.0.inner.transfers.run(owner(&caller), TRANSFER_BUDGET, move |call| {
            Fs { call, ..fs }.transfer(&who, &request, &mut |progress| drop(out.send(&progress)))
        })
    }

    fn remove(&self, caller: Caller, request: Remove) -> Answer<'_, ()> {
        self.run(&caller, move |fs, who| fs.remove(who, &request))
    }

    fn trash(&self, caller: Caller, request: At) -> Answer<'_, ()> {
        self.run(&caller, move |fs, who| fs.trash(who, &request.path))
    }

    fn known_dirs(&self, caller: Caller, _request: ()) -> Answer<'_, KnownDirs> {
        self.run(&caller, move |fs, who| fs.known_dirs(who))
    }
}

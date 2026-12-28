use std::{collections::BTreeMap, sync::Arc};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::owner,
};
use fuyu_system_machine::process::{
    Entry, Follow, Info, Keep, Kept, KeptId, Named, Output, Pid, Process as Contract, Run, Said,
    Which, WriteStdin,
};

use super::Processes;

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub struct ProcessService(pub Arc<Processes>);

impl Contract for ProcessService {
    fn run(&self, caller: Caller, request: Run) -> Answer<'_, Output> {
        self.0.run(owner(&caller), request)
    }

    fn keep(&self, caller: Caller, request: Keep) -> Answer<'_, Kept> {
        self.0.keep(owner(&caller), request)
    }

    fn kept(&self, caller: Caller, _: ()) -> Answer<'_, Vec<Kept>> {
        let kept = self.0.residents.kept(owner(&caller));
        Box::pin(std::future::ready(Ok(kept)))
    }

    fn let_go(&self, caller: Caller, request: KeptId) -> Answer<'_, bool> {
        self.0.let_go(owner(&caller), request.id)
    }

    fn write_stdin(&self, caller: Caller, request: WriteStdin) -> Answer<'_, ()> {
        self.0.write_stdin(owner(&caller), request)
    }

    fn close_stdin(&self, caller: Caller, request: KeptId) -> Answer<'_, ()> {
        self.0.close_stdin(owner(&caller), request.id)
    }

    fn lines(&self, caller: Caller, request: Follow) -> Answer<'_, Vec<Said>> {
        let lines = self.0.residents.lines(owner(&caller), &request);
        Box::pin(std::future::ready(lines.map_err(Into::into)))
    }

    fn which(&self, _: Caller, request: Which) -> Answer<'_, Option<String>> {
        self.0.which(request.name)
    }

    fn login_env(&self, _: Caller, _: ()) -> Answer<'_, BTreeMap<String, String>> {
        self.0.login_env()
    }

    fn list(&self, _: Caller, _: ()) -> Answer<'_, Vec<Entry>> {
        self.0.list()
    }

    fn info(&self, _: Caller, request: Pid) -> Answer<'_, Info> {
        self.0.info(request.pid)
    }

    fn info_env(&self, caller: Caller, request: Named) -> Answer<'_, Info> {
        self.0.info_env(owner(&caller), request)
    }
}

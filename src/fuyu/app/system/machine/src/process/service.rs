use std::{collections::BTreeMap, sync::Arc};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::owner,
};
use fuyu_system_machine::process::{
    Entry, Info, Named, Output, Pid, Process as Contract, Run, Which,
};

use super::Processes;

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub struct ProcessService(pub Arc<Processes>);

impl Contract for ProcessService {
    fn run(&self, caller: Caller, request: Run) -> Answer<'_, Output> {
        self.0.run(owner(&caller), request)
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

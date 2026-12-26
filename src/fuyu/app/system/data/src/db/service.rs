use app_system_base::flow::Flow;
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_data::db::{
    Changed, Changes, Close, Db as Contract, Execute, Open, Opened, Page, Query, Transaction, Watch,
};

use super::Db;

pub struct DbService(pub Db);

impl DbService {
    pub fn changed(&self, caller: Caller, watch: Watch, out: Out<Changed>) -> Flow {
        self.0.changed(&owner(&caller), watch.db, out)
    }
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

fn owner(caller: &Caller) -> String {
    caller.plugin().unwrap_or("").to_owned()
}

impl Contract for DbService {
    fn open(&self, caller: Caller, request: Open) -> Answer<'_, Opened> {
        Box::pin(async move { Ok(self.0.open(&owner(&caller), &request)?) })
    }

    fn execute(&self, caller: Caller, request: Execute) -> Answer<'_, Changes> {
        Box::pin(async move {
            Ok(self
                .0
                .execute(&owner(&caller), request.db, request.statement)
                .await?)
        })
    }

    fn transaction(&self, caller: Caller, request: Transaction) -> Answer<'_, Vec<Changes>> {
        Box::pin(async move {
            Ok(self
                .0
                .transaction(&owner(&caller), request.db, request.statements)
                .await?)
        })
    }

    fn close(&self, caller: Caller, request: Close) -> Answer<'_, ()> {
        Box::pin(async move { Ok(self.0.close(&owner(&caller), request.db)?) })
    }

    fn query(&self, caller: Caller, request: Query, out: Out<Page>) -> Answer<'_, ()> {
        Box::pin(async move {
            let send = move |page: Page| {
                out.send(&page)
                    .map_err(|failure| app_system_base::Error::failed(failure.message))
            };
            let who = owner(&caller);
            let asked = self
                .0
                .query(&who, request.db, request.statement, request.page_rows, send);
            Ok(asked.await?)
        })
    }
}

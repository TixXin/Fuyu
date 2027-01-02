use std::time::Duration;

use fuyu_system_base::{
    BoxFuture, Bytes, Caller, Failure,
    blob::{Blob as Contract, Id, Lend, Read, Save, Saved},
};

use super::Blobs;
use crate::reply::{owner, reply};

const BUDGET: Duration = Duration::from_secs(60);

pub struct BlobService(pub Blobs);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Contract for BlobService {
    fn read(&self, caller: Caller, request: Read) -> Answer<'_, Bytes> {
        let who = owner(&caller);
        match self
            .0
            .read_memory(who, request.id, request.offset, request.length)
        {
            Ok(Some(bytes)) => reply(Ok(Bytes(bytes))),
            Err(error) => reply(Err(error)),
            Ok(None) => {
                let (blobs, who) = (self.0.clone(), who.to_owned());
                self.0.inner.calls.run(owner(&caller), BUDGET, move |_| {
                    blobs
                        .read(&who, request.id, request.offset, request.length)
                        .map(Bytes)
                })
            }
        }
    }

    fn size(&self, caller: Caller, request: Id) -> Answer<'_, u64> {
        reply(self.0.size(owner(&caller), request.id))
    }

    fn save(&self, caller: Caller, request: Save) -> Answer<'_, Saved> {
        let (blobs, who) = (self.0.clone(), owner(&caller).to_owned());
        self.0.inner.calls.run(owner(&caller), BUDGET, move |call| {
            let path = blobs.save_for(&who, request.id, &request.path, &call)?;
            Ok(Saved::new(path))
        })
    }

    fn release(&self, caller: Caller, request: Id) -> Answer<'_, bool> {
        reply(Ok(self.0.remove(owner(&caller), request.id)))
    }

    fn lend(&self, caller: Caller, request: Lend) -> Answer<'_, ()> {
        let who = owner(&caller);
        reply(
            self.0
                .lend(who, request.id, &request.plugin, request.seconds),
        )
    }
}

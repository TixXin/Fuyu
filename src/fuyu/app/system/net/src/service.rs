use app_system_base::Error;
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_net::net::{Chunk, Net as Contract, Request};

use crate::Net;

pub struct NetService(pub Net);

impl Contract for NetService {
    fn request(
        &self,
        caller: Caller,
        request: Request,
        out: Out<Chunk>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let owner = caller.plugin().unwrap_or("").to_owned();
            let send = move |chunk: Chunk| {
                out.send(&chunk)
                    .map_err(|failure| Error::failed(failure.message))
            };
            Ok(self.0.request(&owner, request, send).await?)
        })
    }
}

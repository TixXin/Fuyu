use app_system_base::Error;
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_net::net::{Chunk, Net as Contract, Download, Progress, Request};

use crate::Net;

pub struct NetService(pub Net);

impl Contract for NetService {
    fn cancel_download(&self, caller: Caller, path: String) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move { Ok(self.0.cancel_download(caller.plugin().unwrap_or(""), &path)) })
    }

    fn download(
        &self,
        caller: Caller,
        ask: Download,
        out: Out<Progress>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            Ok(self.0.download(caller.plugin().unwrap_or(""), ask, out).await?)
        })
    }

    fn request(
        &self,
        caller: Caller,
        request: Request,
        out: Out<Chunk>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let owner = caller.plugin().unwrap_or("").to_owned();
            let send = move |chunk: Chunk| {
                out.send(&chunk).map_err(|failure| match failure.code.as_str() {
                    "busy" => Error::busy(failure.message),
                    Failure::CANCELLED | Failure::PEER_GONE => Error::gone(failure.message),
                    _ => Error::failed(failure.message),
                })
            };
            Ok(self.0.request(&owner, request, send).await?)
        })
    }

    fn proxy_for(
        &self,
        _caller: Caller,
        url: String,
    ) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async move { Ok(self.0.proxy_for(&url).await?) })
    }
}

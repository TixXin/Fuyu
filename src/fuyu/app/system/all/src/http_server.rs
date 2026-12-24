use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{blob::Blobs, events::Streams};
use app_system_net::http_server::{HttpServer, HttpServerService};
use fuyu_system_net::http_server::HttpServerV1;

pub fn http_server(kernel: &Kernel, blobs: Blobs, port: u16) -> Result<HttpServer, String> {
    let streams = Streams::default();
    let server = HttpServer::new(Arc::new(streams.clone()), blobs, port);
    let service = Arc::new(HttpServerService {
        server: server.clone(),
        streams,
    });
    let released = server.clone();
    kernel.system(
        "http-server",
        move |plugin| released.release(plugin),
        move |ctx| {
            let (asking, going) = (Arc::clone(&service), Arc::clone(&service));
            ctx.provide::<HttpServerV1>(service)
                .own(HttpServerV1::request(), move |caller, (), out| {
                    asking.request(caller, out)
                })
                .own(HttpServerV1::gone(), move |caller, (), out| {
                    going.gone(caller, out)
                });
            Ok(())
        },
    )?;
    Ok(server)
}

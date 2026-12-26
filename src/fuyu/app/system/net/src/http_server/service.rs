use app_system_base::{
    Result,
    events::Streams,
    flow::Flow,
    reply::{in_background, owner},
};
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_net::http_server::{
    Close, Gone, HttpServer as Contract, Listen, Listening, Mount, Mounted, Request, Respond,
    SERVICE, Unmount, event,
};

use super::HttpServer;

pub struct HttpServerService {
    pub server: HttpServer,
    pub streams: Streams,
}

type Answer<'a, T> = BoxFuture<'a, std::result::Result<T, Failure>>;

impl HttpServerService {
    pub fn request(&self, caller: Caller, out: Out<Request>) -> Flow {
        self.streams
            .listen(owner(&caller), SERVICE, event::REQUEST, out, || {})
    }

    pub fn gone(&self, caller: Caller, out: Out<Gone>) -> Flow {
        self.streams
            .listen(owner(&caller), SERVICE, event::GONE, out, || {})
    }

    fn run<T: Send + 'static>(
        &self,
        caller: &Caller,
        work: impl FnOnce(HttpServer, &str) -> Result<T> + Send + 'static,
    ) -> Answer<'_, T> {
        let (server, who) = (self.server.clone(), owner(caller).to_owned());
        in_background(move || work(server, &who))
    }
}

impl Contract for HttpServerService {
    fn listen(&self, caller: Caller, request: Listen) -> Answer<'_, Listening> {
        self.run(&caller, move |server, who| server.listen(who, request.port))
    }

    fn mount(&self, caller: Caller, request: Mount) -> Answer<'_, Mounted> {
        self.run(&caller, move |server, who| server.mount(who, request))
    }

    fn unmount(&self, caller: Caller, request: Unmount) -> Answer<'_, ()> {
        self.run(&caller, move |server, who| {
            server.unmount(who, request.port, &request.path)
        })
    }

    fn close(&self, caller: Caller, request: Close) -> Answer<'_, ()> {
        self.run(&caller, move |server, who| server.close(who, request.port))
    }

    fn respond(&self, caller: Caller, request: Respond) -> Answer<'_, ()> {
        self.run(&caller, move |server, who| server.respond(who, request))
    }

    fn pending(&self, caller: Caller, _request: ()) -> Answer<'_, Vec<Request>> {
        self.run(&caller, move |server, who| Ok(server.pending(who)))
    }
}

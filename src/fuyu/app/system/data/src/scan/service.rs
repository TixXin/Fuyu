use app_system_base::{Error, flow::Flow, reply::owner};
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_data::scan::{
    Grown, Lines, LinesPage, Scan as Contract, StreamLines, StreamLinesPage, Tail, Tree, TreePage,
};
use serde::Serialize;

use super::{Scan, cancellable};

pub struct ScanService(pub Scan);

impl ScanService {
    pub fn tail(&self, caller: Caller, request: Tail, out: Out<Grown>) -> Flow {
        self.0.tail(owner(&caller), request, out)
    }
}

fn sender<T: Serialize + 'static>(out: Out<T>) -> impl FnMut(T) -> Result<(), Error> + Send {
    move |part| {
        out.send(&part)
            .map_err(|failure| Error::failed(failure.message))
    }
}

impl Contract for ScanService {
    fn tree(
        &self,
        caller: Caller,
        request: Tree,
        out: Out<TreePage>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        let (scan, who) = (self.0.clone(), owner(&caller).to_owned());
        Box::pin(async move {
            let send = sender(out);
            let work = cancellable(move |cancel| scan.walk(&who, &request, cancel, send));
            Ok(work.await?)
        })
    }

    fn lines(
        &self,
        caller: Caller,
        request: Lines,
        out: Out<LinesPage>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        let (scan, who) = (self.0.clone(), owner(&caller).to_owned());
        Box::pin(async move {
            let send = sender(out);
            let work = cancellable(move |cancel| scan.find(&who, &request, cancel, send));
            Ok(work.await?)
        })
    }

    fn stream_lines(
        &self,
        caller: Caller,
        request: StreamLines,
        out: Out<StreamLinesPage>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        let (scan, who) = (self.0.clone(), owner(&caller).to_owned());
        Box::pin(async move {
            let send = sender(out);
            let work = cancellable(move |cancel| scan.stream(&who, &request, cancel, send));
            Ok(work.await?)
        })
    }
}

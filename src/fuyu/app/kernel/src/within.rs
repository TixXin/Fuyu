use std::{
    future::{Future, poll_fn},
    task::Poll,
};

use tokio::runtime::Handle;

pub(crate) fn within<F: Future>(
    runtime: &Handle,
    future: F,
) -> impl Future<Output = F::Output> + use<F> {
    let runtime = runtime.clone();
    let mut future = Box::pin(future);
    poll_fn(move |cx| -> Poll<F::Output> {
        let _here = runtime.enter();
        future.as_mut().poll(cx)
    })
}

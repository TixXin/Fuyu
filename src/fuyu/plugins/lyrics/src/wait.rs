use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{Timer, Wait};

pub async fn both<A: Future, B: Future>(first: A, second: B) -> (A::Output, B::Output) {
    let (mut first, mut second) = (pin!(first), pin!(second));
    let (mut a, mut b) = (None, None);
    poll_fn(|context| {
        if a.is_none()
            && let Poll::Ready(value) = first.as_mut().poll(context)
        {
            a = Some(value);
        }
        if b.is_none()
            && let Poll::Ready(value) = second.as_mut().poll(context)
        {
            b = Some(value);
        }
        match (a.take(), b.take()) {
            (Some(a), Some(b)) => Poll::Ready((a, b)),
            unfinished => {
                (a, b) = unfinished;
                Poll::Pending
            }
        }
    })
    .await
}

pub async fn unless<A: Future>(work: A, over: impl Fn() -> bool) -> Option<A::Output> {
    let mut work = pin!(work);
    poll_fn(|context| if over() { Poll::Ready(None) } else { work.as_mut().poll(context).map(Some) }).await
}

pub async fn within<A: Future>(timer: &dyn Timer, millis: u64, work: A) -> Option<A::Output> {
    let (mut work, mut over) = (pin!(work), timer.wait(Caller::default(), Wait::new(millis)));
    poll_fn(|context| match work.as_mut().poll(context) {
        Poll::Ready(done) => Poll::Ready(Some(done)),
        Poll::Pending => over.as_mut().poll(context).map(|_| None),
    })
    .await
}

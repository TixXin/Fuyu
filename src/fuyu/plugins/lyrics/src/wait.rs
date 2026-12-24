use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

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

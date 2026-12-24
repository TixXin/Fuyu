use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll},
};

#[derive(Debug, Clone, Default)]
pub struct Halt(Arc<AtomicBool>);

impl Halt {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn guard<F: Future>(&self, work: F) -> Guarded<F> {
        Guarded { halt: self.clone(), work: Some(Box::pin(work)) }
    }
}

pub struct Guarded<F> {
    halt: Halt,
    work: Option<Pin<Box<F>>>,
}

impl<F: Future> Future for Guarded<F> {
    type Output = Option<F::Output>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        if self.halt.0.load(Ordering::Relaxed) {
            self.work = None;
        }
        let Some(work) = self.work.as_mut() else { return Poll::Ready(None) };
        let done = work.as_mut().poll(context).map(Some);
        if done.is_ready() {
            self.work = None;
        }
        done
    }
}

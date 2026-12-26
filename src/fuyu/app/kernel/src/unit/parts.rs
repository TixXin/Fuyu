use std::sync::Arc;

use fuyu_api::{Failure, Parts};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, watch};

use super::{Msg, pump::BODY};

const BYTES: usize = 16 << 20;
const OVERHEAD: usize = 128;

pub(crate) struct Space {
    _bytes: OwnedSemaphorePermit,
    _slot: OwnedSemaphorePermit,
}

#[derive(Clone)]
pub(super) struct Budget {
    bytes: Arc<Semaphore>,
    slots: Arc<Semaphore>,
}

#[derive(Clone)]
struct Sender {
    budget: Budget,
    tx: mpsc::UnboundedSender<Msg>,
    alive: watch::Receiver<()>,
    id: u64,
}

fn cancelled() -> Failure {
    Failure::new(Failure::CANCELLED, "the call ended")
}

fn gone() -> Failure {
    Failure::new(Failure::PEER_GONE, "the receiver is closed")
}

fn full() -> Failure {
    Failure::new("busy", "the parts come faster than they are read")
}

impl Budget {
    pub(super) fn new(queued: usize) -> Self {
        let slots = Arc::new(Semaphore::new(queued.min(Semaphore::MAX_PERMITS)));
        if queued == 0 {
            slots.close();
        }
        Self {
            bytes: Arc::new(Semaphore::new(BYTES)),
            slots,
        }
    }

    pub(super) fn parts(
        &self,
        tx: mpsc::UnboundedSender<Msg>,
        id: u64,
        alive: watch::Receiver<()>,
    ) -> Parts {
        let sender = Sender { budget: self.clone(), tx, id, alive };
        let now = sender.clone();
        Parts::checked(move |body| now.send(body)).with_wait(move |body| {
            let sender = sender.clone();
            Box::pin(async move { sender.deliver(body).await })
        })
    }
}

impl Sender {
    fn cost(&self, size: usize) -> Result<u32, Failure> {
        if self.tx.is_closed() {
            return Err(gone());
        }
        if self.alive.has_changed().is_err() {
            return Err(cancelled());
        }
        if self.budget.slots.is_closed() {
            return Err(full());
        }
        if size > BODY {
            return Err(Failure::new(Failure::TOO_LARGE, "one part is too large"));
        }
        Ok((size + OVERHEAD) as u32)
    }

    fn send(&self, body: Vec<u8>) -> Result<(), Failure> {
        let cost = self.cost(body.len())?;
        let slot = self.budget.slots.clone().try_acquire_owned().map_err(|_| full())?;
        let bytes = self.budget.bytes.clone().try_acquire_many_owned(cost).map_err(|_| full())?;
        self.enqueue(body, Space { _bytes: bytes, _slot: slot })
    }

    async fn deliver(mut self, body: Vec<u8>) -> Result<(), Failure> {
        let cost = self.cost(body.len())?;
        let reserve = async {
            let slot = self.budget.slots.clone().acquire_owned().await.map_err(|_| gone())?;
            let bytes = self.budget.bytes.clone().acquire_many_owned(cost).await.map_err(|_| gone())?;
            Ok::<_, Failure>(Space { _bytes: bytes, _slot: slot })
        };
        let space = tokio::select! {
            _ = self.tx.closed() => return Err(gone()),
            _ = self.alive.changed() => return Err(cancelled()),
            space = reserve => space,
        };
        self.enqueue(body, space?)
    }

    fn enqueue(&self, body: Vec<u8>, space: Space) -> Result<(), Failure> {
        self.alive.has_changed().map_err(|_| cancelled())?;
        let message = Msg::ReplyPart { id: self.id, alive: self.alive.clone(), body, space };
        self.tx.send(message).map_err(|_| gone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fuyu_api::Out;
    use std::task::{Context, Waker};

    #[tokio::test]
    async fn parts_spend_bytes_before_receipt_and_stop_with_the_call() {
        let budget = Budget::new(100);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let (call, alive) = watch::channel(());
        let parts = budget.parts(tx, 1, alive);
        let out = Out::new(parts.clone());
        let piece = "x".repeat(3 << 20);
        for _ in 0..5 {
            out.send(&piece).unwrap();
        }
        assert!(out.send(&piece).unwrap_err().is("busy"));
        let mut waiting = std::pin::pin!(parts.deliver(vec![0; 3 << 20]));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(waiting.as_mut().poll(&mut cx).is_pending());
        drop(rx.try_recv().unwrap());
        waiting.await.unwrap();
        drop(call);
        assert!(parts.try_give(vec![]).unwrap_err().is(Failure::CANCELLED));
        drop(rx);
        assert!(parts.try_give(vec![]).unwrap_err().is(Failure::PEER_GONE));
    }

    #[tokio::test]
    async fn a_full_queue_wakes_waiting_senders_on_cancel() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let (call, alive) = watch::channel(());
        let parts = Budget::new(1).parts(tx, 1, alive);
        parts.try_give(vec![1]).unwrap();
        assert!(parts.try_give(vec![2]).unwrap_err().is("busy"));
        let mut waiting = std::pin::pin!(parts.deliver(vec![3]));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(waiting.as_mut().poll(&mut cx).is_pending());
        drop(call);
        assert!(waiting.await.unwrap_err().is(Failure::CANCELLED));
    }
}

use std::collections::{HashMap, VecDeque};
use std::future::{poll_fn, Future};
use std::pin::pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use fuyu_base::user_error::UserError;
use tokio::sync::oneshot;

const MAX_EARLY: usize = 32;

struct Requests {
    running: Option<HashMap<String, oneshot::Sender<()>>>,
    early: VecDeque<String>,
}

static REQUESTS: Mutex<Requests> = Mutex::new(Requests { running: None, early: VecDeque::new() });

fn requests() -> MutexGuard<'static, Requests> {
    REQUESTS.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Slot(String);

impl Drop for Slot {
    fn drop(&mut self) {
        if let Some(running) = requests().running.as_mut() {
            running.remove(&self.0);
        }
    }
}

fn stopped_error() -> UserError {
    UserError::new("ai.stopped", "The answer was stopped.")
}

fn start(id: &str) -> Option<oneshot::Receiver<()>> {
    let mut requests = requests();
    if let Some(at) = requests.early.iter().position(|early| early == id) {
        requests.early.remove(at);
        return None;
    }
    let (sender, receiver) = oneshot::channel();
    requests.running.get_or_insert_default().insert(id.to_owned(), sender);
    Some(receiver)
}

pub fn stop(id: &str) {
    let mut requests = requests();
    if let Some(sender) = requests.running.as_mut().and_then(|running| running.remove(id)) {
        let _ = sender.send(());
        return;
    }
    if requests.early.len() == MAX_EARLY {
        requests.early.pop_front();
    }
    requests.early.push_back(id.to_owned());
}

pub async fn stoppable<T>(id: Option<String>, work: impl Future<Output = Result<T, UserError>>) -> Result<T, UserError> {
    let Some(id) = id else { return work.await };
    let stopped = start(&id).ok_or_else(stopped_error)?;
    let _slot = Slot(id);
    let (mut work, mut stopped) = (pin!(work), pin!(stopped));
    poll_fn(|context| {
        if stopped.as_mut().poll(context).is_ready() {
            return Poll::Ready(Err(stopped_error()));
        }
        work.as_mut().poll(context)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::{requests, stop, stoppable, MAX_EARLY};
    use fuyu_base::user_error::UserError;

    fn block_on<T>(work: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(work)
    }

    #[test]
    fn a_stop_that_arrives_before_its_request_still_counts_once() {
        stop("early");
        assert_eq!(block_on(stoppable(Some("early".into()), async { Ok(1) })).unwrap_err().code(), "ai.stopped");
        assert_eq!(block_on(stoppable(Some("early".into()), async { Ok(2) })).unwrap(), 2);
        for index in 0..MAX_EARLY * 2 {
            stop(&format!("gone-{index}"));
        }
        assert!(requests().early.len() <= MAX_EARLY);
    }

    #[test]
    fn a_finished_request_leaves_nothing_behind() {
        assert_eq!(block_on(stoppable(Some("done".into()), async { Ok(3) })).unwrap(), 3);
        let failed: Result<(), _> = block_on(stoppable(Some("failed".into()), async { Err(UserError::new("ai.empty", "Ask something.")) }));
        assert_eq!(failed.unwrap_err().code(), "ai.empty");
        let requests = requests();
        assert!(requests.running.as_ref().is_none_or(|running| !running.contains_key("done") && !running.contains_key("failed")));
    }
}

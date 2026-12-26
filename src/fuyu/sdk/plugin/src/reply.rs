use std::{
    future::poll_fn,
    sync::{Arc, Mutex, PoisonError, Weak},
    task::{Poll, Waker},
};

use crate::{Failure, Handle};

struct Pending<T> {
    answer: Option<Result<T, Failure>>,
    waker: Option<Waker>,
}

/// 服务向插件要一次答复。把它放在标了 `#[serde(skip)]` 的内部动作中。
pub struct Reply<T>(Weak<Mutex<Pending<T>>>);

impl<T> Reply<T> {
    /// 调用方已经撤销请求时返回真。
    pub fn cancelled(&self) -> bool {
        self.0.strong_count() == 0
    }

    /// 交回答复。调用已取消时返回假。
    pub fn send(mut self, answer: Result<T, Failure>) -> bool {
        self.finish(answer)
    }

    fn finish(&mut self, answer: Result<T, Failure>) -> bool {
        let Some(cell) = std::mem::take(&mut self.0).upgrade() else { return false };
        let wake = {
            let mut pending = cell.lock().unwrap_or_else(PoisonError::into_inner);
            pending.answer = Some(answer);
            pending.waker.take()
        };
        if let Some(waker) = wake {
            waker.wake();
        }
        true
    }
}

impl<T> Drop for Reply<T> {
    fn drop(&mut self) {
        if !self.cancelled() {
            self.finish(Err(Failure::new(Failure::CANCELLED, "request dropped without an answer")));
        }
    }
}

impl<A> Handle<A> {
    /// 让插件在 act 里读写状态，并等它给出结果。沿用发起服务调用的编号。
    pub async fn request<T>(&self, action: impl FnOnce(Reply<T>) -> A) -> Result<T, Failure> {
        let cell = Arc::new(Mutex::new(Pending { answer: None, waker: None }));
        self.post(action(Reply(Arc::downgrade(&cell))));
        poll_fn(|cx| {
            let mut pending = cell.lock().unwrap_or_else(PoisonError::into_inner);
            match pending.answer.take() {
                Some(answer) => Poll::Ready(answer),
                None => {
                    pending.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }).await
    }
}

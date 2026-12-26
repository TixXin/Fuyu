use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_api::{Failure, Out, Parts, decode_result};
use serde::{Serialize, de::DeserializeOwned};

use crate::Movable;

/// 收下来的分段答复。调用做完后用 [`Collected::take`] 取。
pub struct Collected<T> {
    kept: Arc<Mutex<Vec<Vec<u8>>>>,
    kind: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned> Collected<T> {
    pub fn take(&self) -> Result<Vec<T>, Failure> {
        let parts = std::mem::take(&mut *self.kept.lock().unwrap_or_else(PoisonError::into_inner));
        parts.iter().map(|part| decode_result(part)).collect()
    }
}

/// 调 `stream fn` 用：第一个值交给调用，第二个在调用做完后取出每一段。
pub fn collect<T: Serialize + DeserializeOwned>() -> (Out<T>, Collected<T>) {
    let kept: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let into = Arc::clone(&kept);
    let give = move |part| into.lock().unwrap_or_else(PoisonError::into_inner).push(part);
    (Out::new(Parts::new(Arc::new(give))), Collected { kept, kind: PhantomData })
}

/// 边到边处理的那种分段答复。调用做完后用 [`Handled::done`] 看有没有读不懂的。
pub struct Handled(Arc<Mutex<Result<(), Failure>>>);

impl Handled {
    pub fn done(&self) -> Result<(), Failure> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// 和 [`collect`] 一样调 `stream fn`，但每来一段就交给 `on`，不攒着。每一段各算一轮的计算量，
/// 所以答复可能很长时用它：全收齐了再处理，几千行就会超出一轮的上限。读不懂一段后，后面的不再交。
pub fn each<T: Serialize + DeserializeOwned>(on: impl FnMut(T) + Movable + 'static) -> (Out<T>, Handled) {
    let state = Arc::new(Mutex::new(Ok(())));
    let handled = Handled(Arc::clone(&state));
    let on = Mutex::new(on);
    let give = move |part: Vec<u8>| {
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.is_ok() {
            *state = decode_result(&part).map(|part| on.lock().unwrap_or_else(PoisonError::into_inner)(part));
        }
    };
    (Out::new(Parts::new(Arc::new(give))), handled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_handled_as_they_come_until_one_cannot_be_read() {
        let seen: Arc<Mutex<Vec<u32>>> = Arc::default();
        let (out, handled) = each::<u32>({
            let seen = Arc::clone(&seen);
            move |part| seen.lock().expect("seen").push(part)
        });
        out.send(&1).expect("sent");
        assert_eq!(*seen.lock().expect("seen"), [1]);
        assert!(handled.done().is_ok());
        let parts = out.into_parts();
        parts.give(b"nonsense".to_vec());
        parts.give(b"2".to_vec());
        assert_eq!(*seen.lock().expect("seen"), [1]);
        assert_eq!(handled.done().expect_err("unreadable").code, Failure::BAD_RESULT);
    }
}

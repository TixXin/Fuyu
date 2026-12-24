use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_api::{Failure, Out, Parts, decode};
use serde::{Serialize, de::DeserializeOwned};

/// 收下来的分段答复。调用做完后用 [`Collected::take`] 取。
pub struct Collected<T> {
    kept: Arc<Mutex<Vec<Vec<u8>>>>,
    kind: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned> Collected<T> {
    pub fn take(&self) -> Result<Vec<T>, Failure> {
        let parts = std::mem::take(&mut *self.kept.lock().unwrap_or_else(PoisonError::into_inner));
        parts.iter().map(|part| decode(part)).collect()
    }
}

/// 调 `stream fn` 用：第一个值交给调用，第二个在调用做完后取出每一段。
pub fn collect<T: Serialize + DeserializeOwned>() -> (Out<T>, Collected<T>) {
    let kept: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let into = Arc::clone(&kept);
    let give = move |part| into.lock().unwrap_or_else(PoisonError::into_inner).push(part);
    (Out::new(Parts::new(Arc::new(give))), Collected { kept, kind: PhantomData })
}

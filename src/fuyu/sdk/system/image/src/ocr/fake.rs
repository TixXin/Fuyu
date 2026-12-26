use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};

use super::{Code, Codes, Look, Ocr, Recognized};
use crate::Error;

#[derive(Default)]
struct State {
    text: Recognized,
    codes: Vec<Code>,
    failure: Option<Error>,
    asked: Vec<Look>,
}

/// A text recognition service for plugin tests: it answers what the test put in, whatever the
/// picture.
#[derive(Default)]
pub struct FakeOcr {
    state: Mutex<State>,
}

impl FakeOcr {
    /// What `recognize` answers from here on.
    pub fn set_text(&self, text: Recognized) {
        self.lock().text = text;
    }

    /// What `read_qr` answers from here on.
    pub fn set_codes(&self, codes: Vec<Code>) {
        self.lock().codes = codes;
    }

    /// Every call fails with this from here on; `None` lets them work again.
    pub fn set_failure(&self, failure: Option<Error>) {
        self.lock().failure = failure;
    }

    /// Every picture looked at so far, oldest first.
    pub fn asked(&self) -> Vec<Look> {
        self.lock().asked.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn look<T>(&self, request: Look, answer: impl FnOnce(&State) -> T) -> Result<T, Failure> {
        let mut state = self.lock();
        state.asked.push(request);
        match &state.failure {
            Some(failure) => Err(failure.clone().into()),
            None => Ok(answer(&state)),
        }
    }
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Ocr for FakeOcr {
    fn recognize(
        &self,
        _caller: Caller,
        request: Look,
    ) -> BoxFuture<'_, Result<Recognized, Failure>> {
        done(self.look(request, |state| state.text.clone()))
    }

    fn read_qr(&self, _caller: Caller, request: Look) -> BoxFuture<'_, Result<Codes, Failure>> {
        done(self.look(request, |state| Codes {
            codes: state.codes.clone(),
        }))
    }
}

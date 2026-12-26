use std::{
    sync::{Arc, mpsc},
    time::Duration,
};

use crate::{Error, Result};

pub type MainThread = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

pub fn on_main<R: Send + 'static>(
    main: &MainThread,
    timeout: Duration,
    work: impl FnOnce() -> R + Send + 'static,
) -> Result<R> {
    let (give, take) = mpsc::channel();
    main(Box::new(move || {
        let _ = give.send(work());
    }));
    take.recv_timeout(timeout).map_err(|error| match error {
        mpsc::RecvTimeoutError::Timeout => Error::timeout("the main thread did not answer"),
        mpsc::RecvTimeoutError::Disconnected => Error::gone("the main thread is shutting down"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Code;

    #[test]
    fn brings_the_answer_back_and_reports_a_lost_main_thread() {
        let inline: MainThread = Arc::new(|work| work());
        assert_eq!(on_main(&inline, Duration::from_secs(1), || 7), Ok(7));
        let gone: MainThread = Arc::new(drop);
        let error = on_main(&gone, Duration::from_secs(1), || 7).unwrap_err();
        assert_eq!(error.code, Code::Gone);
    }
}

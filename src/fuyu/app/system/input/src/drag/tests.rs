use std::{
    pin::pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll, Waker},
    thread,
};

use app_system_base::contract::{BoxFuture, Caller};
use fuyu_system_input::drag::{DragFiles, DragOutcome, Dragging};

use super::{Carry, DragService, there};

fn wait<T>(work: BoxFuture<'_, T>) -> T {
    let mut work = pin!(work);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = work.as_mut().poll(&mut cx) {
            return value;
        }
        thread::yield_now();
    }
}

fn here() -> String {
    std::env::current_dir().expect("a folder").to_string_lossy().into_owned()
}

#[test]
fn only_full_paths_that_exist_are_carried_and_one_bad_one_refuses_all() {
    assert_eq!(there(vec![here()]).expect("a folder that exists").len(), 1);
    assert!(there(Vec::new()).is_err());
    assert!(there(vec![here(), "src".into()]).is_err());
    assert!(there(vec![format!("{}/not-here-at-all", here())]).is_err());
}

#[test]
fn the_outcome_of_the_window_is_the_answer_and_a_refused_request_never_reaches_it() {
    let asked = Arc::new(Mutex::new(0));
    let count = Arc::clone(&asked);
    let carry: Carry = Arc::new(move |_| {
        *count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Box::pin(async { Some(DragOutcome::Cancelled) })
    });
    let service = DragService { carry };
    let ask = |files: Vec<String>| wait(service.start(Caller::default(), DragFiles::new(files)));
    assert_eq!(ask(vec![here()]).expect("an answer"), DragOutcome::Cancelled);
    assert!(ask(vec!["relative".into()]).is_err());
    assert_eq!(*asked.lock().unwrap_or_else(PoisonError::into_inner), 1);
}

#[test]
fn a_main_program_that_cannot_answer_is_unsupported_rather_than_dropped() {
    let service = DragService {
        carry: Arc::new(|_| Box::pin(async { None })),
    };
    let failed = wait(service.start(Caller::default(), DragFiles::new([here()]))).expect_err("no answer");
    assert!(failed.is("unsupported"));
}

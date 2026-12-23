use serde::Deserialize;
use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};
use tauri::AppHandle;

use super::{hotkey::request_hotkey_refresh, popup, service};

const FIRST_PASTE_SETTLE: Duration = Duration::from_millis(350);
const TEXT_CAPTURE_PAUSE: Duration = Duration::from_millis(800);
pub(super) const MAX_STEPS: usize = 500;
pub(super) const MAX_STEP_TEXT: usize = 200_000;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SequenceStep {
    Entry { id: String },
    Text { text: String },
}

static QUEUE: Mutex<Option<VecDeque<SequenceStep>>> = Mutex::new(None);

pub(super) fn steps_of(ids: Vec<String>, steps: Option<Vec<SequenceStep>>) -> Result<Vec<SequenceStep>, String> {
    let steps = steps.unwrap_or_else(|| ids.into_iter().map(|id| SequenceStep::Entry { id }).collect());
    if steps.len() > MAX_STEPS {
        return Err(format!("A paste sequence holds at most {MAX_STEPS} steps."));
    }
    if steps.iter().any(|step| matches!(step, SequenceStep::Text { text } if text.is_empty() || text.len() > MAX_STEP_TEXT)) {
        return Err("A text step must hold some text, at most 200000 bytes.".into());
    }
    Ok(steps)
}

pub(super) fn is_running() -> bool {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}

pub(super) fn stop() {
    if QUEUE.lock().unwrap_or_else(PoisonError::into_inner).take().is_some() {
        request_hotkey_refresh();
    }
}

pub(super) fn start(app: &AppHandle, steps: Vec<SequenceStep>) -> Result<(), String> {
    let mut steps: VecDeque<SequenceStep> = steps.into_iter().collect();
    let Some(first) = steps.pop_front() else {
        return Ok(());
    };
    let sent_keys = match &first {
        SequenceStep::Entry { id } => popup::paste(app, id, popup::PasteOptions::default())?,
        SequenceStep::Text { text } => popup::paste_text_sent(app, text, false)?,
    };
    if steps.is_empty() {
        return Ok(());
    }
    *QUEUE.lock().unwrap_or_else(PoisonError::into_inner) = Some(steps);
    request_hotkey_refresh();
    if sent_keys {
        thread::spawn(|| {
            thread::sleep(FIRST_PASTE_SETTLE);
            advance();
        });
    }
    Ok(())
}

fn put_on_clipboard(step: &SequenceStep) -> Result<(), String> {
    match step {
        SequenceStep::Entry { id } => service().and_then(|service| service.copy_item(id)).map(drop),
        SequenceStep::Text { text } => {
            super::suspend_clipboard_capture(TEXT_CAPTURE_PAUSE);
            super::clipboard_io::write_clipboard_text(text)
        }
    }
}

fn take_next(queue: &Mutex<Option<VecDeque<SequenceStep>>>) -> Option<SequenceStep> {
    let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
    let next = queue.as_mut().and_then(VecDeque::pop_front);
    if queue.as_ref().is_some_and(VecDeque::is_empty) || next.is_none() {
        *queue = None;
    }
    next
}

fn put_next(queue: &Mutex<Option<VecDeque<SequenceStep>>>, mut put: impl FnMut(&SequenceStep) -> Result<(), String>) {
    while let Some(step) = take_next(queue) {
        match put(&step) {
            Ok(()) => return,
            Err(error) => eprintln!("skipped a step of a paste sequence that could not be put on the clipboard: {error}"),
        }
    }
}

pub(super) fn advance() {
    put_next(&QUEUE, put_on_clipboard);
    if !is_running() {
        request_hotkey_refresh();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::{put_next, steps_of, SequenceStep, MAX_STEPS};

    #[test]
    fn old_callers_send_ids_and_new_ones_send_entries_and_text_pieces() {
        let entry = |id: &str| SequenceStep::Entry { id: id.into() };
        assert_eq!(steps_of(vec!["a".into(), "b".into()], None), Ok(vec![entry("a"), entry("b")]));
        let steps: Vec<SequenceStep> = serde_json::from_value(serde_json::json!([{ "kind": "entry", "id": "a" }, { "kind": "text", "text": "第二段" }])).expect("steps");
        assert_eq!(steps_of(vec!["a".into()], Some(steps.clone())), Ok(steps));
        assert!(steps_of(Vec::new(), Some(vec![SequenceStep::Text { text: String::new() }])).is_err());
        assert!(steps_of((0..=MAX_STEPS).map(|index| index.to_string()).collect(), None).is_err());
    }

    #[test]
    fn a_step_that_cannot_be_copied_is_skipped_so_the_last_one_is_not_pasted_twice() {
        let entry = |id: &str| SequenceStep::Entry { id: id.into() };
        let queue = Mutex::new(Some(["gone", "also gone", "b", "c", "gone"].map(entry).into()));
        let mut copied = Vec::new();
        let mut advance = || {
            put_next(&queue, |step| match step {
                SequenceStep::Entry { id } if id.contains("gone") => Err("The file for this entry is no longer there.".into()),
                step => {
                    copied.push(step.clone());
                    Ok(())
                }
            });
            (copied.last().cloned(), queue.lock().expect("queue").is_some())
        };
        assert_eq!(advance(), (Some(entry("b")), true));
        assert_eq!(advance(), (Some(entry("c")), true));
        assert_eq!(advance(), (Some(entry("c")), false));
    }
}

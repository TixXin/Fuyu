use std::sync::{mpsc, Mutex, PoisonError};

use windows::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    EXECUTION_STATE,
};

use crate::system::keep_awake::KeepAwakeLevel;

type Request = (KeepAwakeLevel, mpsc::Sender<Result<(), String>>);

static WORKER: Mutex<Option<mpsc::Sender<Request>>> = Mutex::new(None);

pub(crate) fn flags_for(level: KeepAwakeLevel) -> EXECUTION_STATE {
    match level {
        KeepAwakeLevel::Off => ES_CONTINUOUS,
        KeepAwakeLevel::System => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
        KeepAwakeLevel::Display => ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
    }
}

fn spawn_worker() -> Result<mpsc::Sender<Request>, String> {
    let (tx, rx) = mpsc::channel::<Request>();
    std::thread::Builder::new()
        .name("keep-awake-win32".into())
        .spawn(move || {
            while let Ok((level, reply)) = rx.recv() {
                let previous = unsafe { SetThreadExecutionState(flags_for(level)) };
                let outcome = if previous.0 == 0 {
                    Err("SetThreadExecutionState failed.".to_string())
                } else {
                    Ok(())
                };
                let _ = reply.send(outcome);
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(tx)
}

fn sender_for(level: KeepAwakeLevel) -> Result<Option<mpsc::Sender<Request>>, String> {
    let mut guard = WORKER.lock().unwrap_or_else(PoisonError::into_inner);
    if level == KeepAwakeLevel::Off && guard.is_none() {
        return Ok(None);
    }
    if guard.is_none() {
        *guard = Some(spawn_worker()?);
    }
    Ok(guard.clone())
}

pub(crate) fn apply(level: KeepAwakeLevel) -> Result<(), String> {
    let Some(sender) = sender_for(level)? else {
        return Ok(());
    };
    let (reply_tx, reply_rx) = mpsc::channel();
    if sender.send((level, reply_tx)).is_err() {
        let mut guard = WORKER.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = None;
        return Err("Keep-awake worker thread stopped.".to_string());
    }
    reply_rx
        .recv()
        .map_err(|_| "Keep-awake worker dropped response.".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_levels_to_execution_state_flags() {
        assert_eq!(flags_for(KeepAwakeLevel::Off), ES_CONTINUOUS);
        assert_eq!(flags_for(KeepAwakeLevel::System), ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        assert_eq!(
            flags_for(KeepAwakeLevel::Display),
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        );
    }
}

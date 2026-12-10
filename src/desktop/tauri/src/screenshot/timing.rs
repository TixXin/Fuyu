use std::{
    io::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock, PoisonError},
    time::Instant,
};

static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
static OPENED: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

fn file() -> Option<&'static PathBuf> {
    FILE.get_or_init(|| std::env::var_os("FUYU_SCREENSHOT_TIMING").filter(|path| !path.is_empty()).map(PathBuf::from)).as_ref()
}

fn write(stage: &str, since: Instant) {
    let Some(path) = file() else {
        return;
    };
    if let Ok(mut out) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(out, "{stage}\t{}", since.elapsed().as_millis());
    }
}

pub(super) fn now() -> Option<Instant> {
    file().map(|_| Instant::now())
}

pub(super) fn opening() {
    if file().is_some() {
        *OPENED.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), false));
    }
}

pub(super) fn opened(stage: &str) {
    if let Some((since, _)) = *OPENED.lock().unwrap_or_else(PoisonError::into_inner) {
        write(stage, since);
    }
}

pub(super) fn since_last(stage: &str) {
    let opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner).map(|(since, _)| since);
    if let Some(since) = opened.or_else(now) {
        write(stage, since);
    }
}

pub(super) fn shown() {
    let first = OPENED.lock().unwrap_or_else(PoisonError::into_inner).as_mut().filter(|(_, shown)| !*shown).map(|(since, shown)| {
        *shown = true;
        *since
    });
    if let Some(since) = first {
        write("shown", since);
    }
}

pub(super) fn finished(stage: &str, since: Option<Instant>) {
    if let Some(since) = since {
        write(stage, since);
    }
}

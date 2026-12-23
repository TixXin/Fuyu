use std::sync::OnceLock;

use serde::Serialize;

pub const DISPLAYS_AWAKE_EVENT: &str = "displays-awake-changed";

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplaysAwakePayload {
    pub awake: bool,
}

type Emit = Box<dyn Fn(DisplaysAwakePayload) + Send + Sync>;

static EMIT: OnceLock<Emit> = OnceLock::new();

fn on_change(awake: bool) {
    if let Some(emit) = EMIT.get() {
        emit(DisplaysAwakePayload { awake });
    }
}

pub fn init_with(emit: impl Fn(DisplaysAwakePayload) + Send + Sync + 'static) {
    let _ = EMIT.set(Box::new(emit));
    if let Err(error) = fuyu_platform::platform::power::watch_displays(on_change) {
        eprintln!("[displays] could not watch the displays: {error}");
    }
}

pub fn displays_awake() -> bool {
    fuyu_platform::platform::power::displays_awake()
}

use std::sync::{Arc, OnceLock};

use crate::runtime::{DefaultHooks, KernelHooks};

static HOOKS: OnceLock<Arc<dyn KernelHooks>> = OnceLock::new();

pub fn install(hooks: Arc<dyn KernelHooks>) {
    let _ = HOOKS.set(hooks);
}

pub fn current() -> &'static dyn KernelHooks {
    static FALLBACK: DefaultHooks = DefaultHooks;
    match HOOKS.get() {
        Some(hooks) => hooks.as_ref(),
        None => &FALLBACK,
    }
}

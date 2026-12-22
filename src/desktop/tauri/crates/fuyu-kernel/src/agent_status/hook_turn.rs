use std::{
    cell::RefCell,
    collections::BTreeSet,
    marker::PhantomData,
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, PoisonError},
    time::Duration,
};

use fuyu_base::user_error::UserError;

pub const LONGEST_WAIT: Duration = Duration::from_secs(30);
pub const BUSY: &str = "Fuyu is still changing the agents' hooks. Nothing was changed this time; try again in a moment.";

static TAKEN: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static FREED: Condvar = Condvar::new();

thread_local! {
    static MINE: RefCell<BTreeSet<PathBuf>> = const { RefCell::new(BTreeSet::new()) };
}

pub struct HookTurn {
    home: Option<PathBuf>,
    this_thread_only: PhantomData<*const ()>,
}

pub fn user_error(error: String) -> UserError {
    if error == BUSY {
        UserError::new("agentHooks.busy", error)
    } else {
        error.into()
    }
}

pub fn take(home_dir: &Path) -> Result<HookTurn, String> {
    take_within(home_dir, LONGEST_WAIT)
}

pub fn take_within(home_dir: &Path, longest: Duration) -> Result<HookTurn, String> {
    let home = home_dir.to_path_buf();
    if MINE.with_borrow(|mine| mine.contains(&home)) {
        return Ok(HookTurn { home: None, this_thread_only: PhantomData });
    }
    let taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut taken, _) = FREED.wait_timeout_while(taken, longest, |taken| taken.contains(&home)).unwrap_or_else(PoisonError::into_inner);
    if !taken.insert(home.clone()) {
        return Err(BUSY.into());
    }
    drop(taken);
    MINE.with_borrow_mut(|mine| mine.insert(home.clone()));
    Ok(HookTurn { home: Some(home), this_thread_only: PhantomData })
}

impl Drop for HookTurn {
    fn drop(&mut self) {
        let Some(home) = self.home.take() else {
            return;
        };
        MINE.with_borrow_mut(|mine| mine.remove(&home));
        TAKEN.lock().unwrap_or_else(PoisonError::into_inner).remove(&home);
        FREED.notify_all();
    }
}

#[cfg(test)]
#[path = "hook_turn_tests.rs"]
mod tests;

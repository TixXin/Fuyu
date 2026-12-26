use app_system_base::{Error, Result, main_thread::MainThread};
use fuyu_system_desktop::permission::State;

use super::{Grants, Turn};

pub struct System;

impl System {
    pub fn new(_: MainThread, _: Turn) -> Self {
        Self
    }
}

impl Grants for System {
    fn look(&self, _: &str, _: Option<&str>) -> Option<State> {
        Some(State::NotNeeded)
    }

    fn page(&self, _: &str) -> Option<&'static str> {
        None
    }

    fn open(&self, _: &str) -> Result<()> {
        Err(Error::unsupported("this system has no such settings"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_system_base::{Code, poll::Poller};
    use fuyu_system_desktop::permission::NAMES;

    use super::*;
    use crate::permission::Permissions;

    #[test]
    fn windows_needs_none_of_them_and_has_no_page_to_open() {
        let system = System::new(Arc::new(|work| work()), Arc::new(|| None));
        let permissions = Arc::new(Permissions::new(Arc::new(system), Poller::default()));
        for name in NAMES {
            assert_eq!(permissions.state(name, None), Ok(State::NotNeeded));
            let refused = permissions.open_settings(name).map_err(|error| error.code);
            assert_eq!(refused, Err(Code::Unsupported));
        }
    }
}

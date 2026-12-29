use std::io;

use super::Standing;

#[cfg_attr(windows, allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Off,
    On,
    NeedsApproval,
}

pub(crate) trait Service: Send + Sync {
    fn status(&self) -> Status;
    fn register(&self) -> io::Result<()>;
    fn unregister(&self) -> io::Result<()>;
    fn show_the_switch(&self);
}

pub(super) struct ServiceAutostart(Box<dyn Service>);

impl ServiceAutostart {
    #[cfg_attr(windows, allow(dead_code))]
    pub(super) fn new(service: Box<dyn Service>) -> Self {
        Self(service)
    }

    pub(super) fn standing(&self) -> Standing {
        match self.0.status() {
            Status::Off => Standing::Off,
            Status::On => Standing::On,
            Status::NeedsApproval => Standing::Blocked,
        }
    }

    pub(super) fn set(&self, on: bool) -> io::Result<Standing> {
        let now = self.0.status();
        if on && now != Status::On {
            let registered = self.0.register();
            if self.0.status() == Status::NeedsApproval {
                self.0.show_the_switch();
                return Ok(Standing::Blocked);
            }
            registered?;
        } else if !on && now != Status::Off {
            self.0.unregister()?;
        }
        Ok(self.standing())
    }

    pub(super) fn show_the_switch(&self) {
        self.0.show_the_switch();
    }
}

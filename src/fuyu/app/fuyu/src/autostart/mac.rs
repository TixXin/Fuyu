use std::io;

use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::NSError;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use super::service::{Service, Status};

pub(super) struct MainApp;

fn read(status: SMAppServiceStatus) -> Status {
    match status {
        SMAppServiceStatus::Enabled => Status::On,
        SMAppServiceStatus::RequiresApproval => Status::NeedsApproval,
        _ => Status::Off,
    }
}

fn told(error: Retained<NSError>) -> io::Error {
    io::Error::other(error.localizedDescription().to_string())
}

impl Service for MainApp {
    fn status(&self) -> Status {
        autoreleasepool(|_| read(unsafe { SMAppService::mainAppService().status() }))
    }

    fn register(&self) -> io::Result<()> {
        autoreleasepool(|_| unsafe { SMAppService::mainAppService().registerAndReturnError() }.map_err(told))
    }

    fn unregister(&self) -> io::Result<()> {
        autoreleasepool(|_| unsafe { SMAppService::mainAppService().unregisterAndReturnError() }.map_err(told))
    }

    fn show_the_switch(&self) {
        autoreleasepool(|_| unsafe { SMAppService::openSystemSettingsLoginItems() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_user_let_through_counts_as_on() {
        assert_eq!(read(SMAppServiceStatus::Enabled), Status::On);
        assert_eq!(read(SMAppServiceStatus::RequiresApproval), Status::NeedsApproval);
        assert_eq!(read(SMAppServiceStatus::NotRegistered), Status::Off);
        assert_eq!(read(SMAppServiceStatus::NotFound), Status::Off);
    }

    #[test]
    fn a_program_outside_an_app_is_not_open_at_login() {
        assert_ne!(MainApp.status(), Status::On);
    }
}

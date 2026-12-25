use std::sync::Arc;

use app_system_all::Permissions;
use fuyu_system_desktop::permission::State;

pub struct Grants(pub Arc<Permissions>);

impl app_shell_settings::Grants for Grants {
    fn state(&self, name: &str) -> State {
        self.0.state(name, None).unwrap_or(State::Unknown)
    }

    fn open(&self, name: &str) -> Result<(), String> {
        self.0
            .open_settings(name)
            .map_err(|error| error.to_string())
    }
}

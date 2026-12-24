use std::process::{Command, Stdio};

use app_system_base::{Error, Result};

use super::Target;

pub fn launch(target: &Target) -> Result<()> {
    let mut command = Command::new("/usr/bin/open");
    match target {
        Target::Address(address) => command.arg(address),
        Target::File(path) => command.arg(path),
    };
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| Error::failed(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::failed("the system could not open this"))
    }
}

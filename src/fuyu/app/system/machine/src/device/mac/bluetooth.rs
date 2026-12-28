use std::process::{Command, Stdio};

use app_system_base::{Error, Result};

use super::super::{
    Found,
    reported::{joined, profiled, registered},
};

const PROFILER: &str = "/usr/sbin/system_profiler";
const REGISTRY: &str = "/usr/sbin/ioreg";

pub(super) fn connected() -> Result<Vec<Found>> {
    let listed = profiled(&said(
        PROFILER,
        &["SPBluetoothDataType", "-json", "-timeout", "10"],
    )?)?;
    let registry = said(
        REGISTRY,
        &["-r", "-c", "AppleDeviceManagementHIDEventService", "-l", "-d", "1", "-w", "0"],
    )?;
    Ok(joined(listed, registered(&registry)))
}

fn said(program: &str, args: &[&str]) -> Result<String> {
    let done = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| Error::failed(error.to_string()))?;
    if !done.status.success() {
        return Err(Error::failed("macOS did not list the Bluetooth devices"));
    }
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
}

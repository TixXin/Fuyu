use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
};

use super::{Failure, Package, extract::PROGRAM_LIMIT};
use crate::backup::names;

fn pipe(
    archive: &Path,
    mode: &str,
    member: Option<&str>,
    output: &mut impl io::Write,
    limit: u64,
) -> Result<(), Failure> {
    let mut child = Command::new("/usr/bin/tar")
        .env_clear()
        .env("LC_ALL", "C")
        .env("COPYFILE_DISABLE", "1")
        .arg(mode).arg(archive).args(member)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn()?;
    let copied = match child.stdout.take() {
        Some(stdout) => io::copy(&mut stdout.take(limit + 1), output),
        None => Err(io::Error::other("tar did not open its output")),
    };
    if !matches!(copied, Ok(size) if size <= limit) {
        let _ = child.kill();
    }
    let status = child.wait()?;
    if copied? > limit || !status.success() {
        return Err(Failure::Archive);
    }
    Ok(())
}

pub(super) fn unpack(package: &Package, archive: &Path, file: &mut File) -> Result<(), Failure> {
    let member = package.member();
    let mut paths = Vec::new();
    pipe(archive, "-tf", None, &mut paths, 16 << 20)?;
    let paths = std::str::from_utf8(&paths).map_err(|_| Failure::BadPath)?;
    if paths.lines().any(|name| !names::is_sound(name.strip_suffix('/').unwrap_or(name))) {
        return Err(Failure::BadPath);
    }
    let mut listed = Vec::new();
    pipe(archive, "-tvf", Some(&member), &mut listed, 4096)?;
    let listing = std::str::from_utf8(&listed).map_err(|_| Failure::Archive)?;
    if !listing.starts_with('-') || listing.lines().count() != 1
        || listing.split_whitespace().next_back() != Some(member.as_str())
        || listing.as_bytes().get(3) != Some(&b'x')
    {
        return Err(Failure::Archive);
    }
    pipe(archive, "-xOf", Some(&member), file, PROGRAM_LIMIT)?;
    file.set_permissions(fs::Permissions::from_mode(0o700))?;
    Ok(())
}

pub(super) fn signature(path: &Path) -> Result<(), Failure> {
    if fs::metadata(path)?.permissions().mode() & 0o100 == 0 {
        return Err(Failure::Program);
    }
    let status = Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict"]).arg(path)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(Failure::Signature);
    }
    Ok(())
}

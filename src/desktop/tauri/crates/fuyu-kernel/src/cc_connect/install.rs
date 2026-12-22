use fuyu_base::user_error::UserError;
use std::{
    fs::{self, File},
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};

use super::locate::{self, EXE_NAME, FOLDER};
use crate::system::{proxy::reqwest_proxy, CommandExt, CREATE_NO_WINDOW};

pub const VERSION: &str = "v1.5.5";
const DOWNLOADS: &str = "https://github.com/chenhg5/cc-connect/releases/download/";
const PINNED: [(&str, &str); 6] = [
    ("cc-connect-v1.5.5-darwin-amd64.tar.gz", "19e7a6ac2b404dbeb9774ef60f244764172a2883ccbbcd8a6cfd52ebe79081ba"),
    ("cc-connect-v1.5.5-darwin-arm64.tar.gz", "4e076abe47fc99ca518beec7f71b438683c0fe00b385dfbf4f55655092df235f"),
    ("cc-connect-v1.5.5-linux-amd64.tar.gz", "8fcc5729938167cc1c6fa3c4f97e1d33220f251f8801ab104de01c5d823f114e"),
    ("cc-connect-v1.5.5-linux-arm64.tar.gz", "a1c1d87eb0b19e5c2887c491819f8f22917941bb3013de5bc84f9bf2cf66897a"),
    ("cc-connect-v1.5.5-windows-amd64.zip", "b9230936b413daff2313397d5cfd701c1608ab3519a2a57ef8ea2b899d5bbec8"),
    ("cc-connect-v1.5.5-windows-arm64.zip", "3ba43a3d3af6ed903971e8b866394c65dfdc033c1dc9853462b4529bdd90d900"),
];
const MAX_ZIP: u64 = 100 << 20;
const MAX_EXE: u64 = 300 << 20;
const TIMEOUT: Duration = Duration::from_secs(600);
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Package {
    pub sha256: String,
    pub bytes: Vec<u8>,
}

fn pinned_sum(name: &str) -> Result<&'static str, UserError> {
    PINNED
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, sum)| *sum)
        .ok_or_else(|| UserError::new("ccConnect.asset", format!("cc-connect {VERSION} has no {name}.")).arg("tag", VERSION).arg("name", name))
}

fn checked(name: &str, bytes: Vec<u8>) -> Result<Package, UserError> {
    let expected = pinned_sum(name)?;
    let actual: String = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
    if actual != expected {
        return Err(UserError::new("ccConnect.checksum", "The downloaded cc-connect does not match the release's checksum; it was thrown away."));
    }
    Ok(Package { sha256: actual, bytes })
}

fn version_in(text: &str) -> Option<[u32; 3]> {
    text.split_whitespace().find_map(|word| {
        let mut parts = word.trim_start_matches('v').splitn(3, '.');
        let mut next = || parts.next()?.split(|ch: char| !ch.is_ascii_digit()).next()?.parse().ok();
        Some([next()?, next()?, next()?])
    })
}

pub fn is_newer(version: &str) -> bool {
    version_in(version).zip(version_in(VERSION)).is_some_and(|(found, pinned)| found > pinned)
}

pub fn newer_there(version: &str, path: &str) -> UserError {
    let version = version.split_whitespace().last().unwrap_or_default();
    UserError::new("ccConnect.newer", format!("A newer cc-connect {version} is already at {path}; it was not replaced by {VERSION}."))
        .arg("version", version)
        .arg("path", path)
        .arg("pinned", VERSION)
}

fn version_of(exe: &Path) -> Option<String> {
    let mut child = Command::new(exe).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn().ok()?;
    let started = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if started.elapsed() > VERSION_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let mut text = String::new();
    child.stdout.take()?.take(4096).read_to_string(&mut text).ok()?;
    text.lines().next().map(|line| line.trim().to_string())
}

fn refuse_older(found: Option<PathBuf>, folder: &Path) -> Result<(), UserError> {
    let downloaded = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|dir| dir.join(EXE_NAME).is_file()).find_map(|dir| {
        let version = dir.file_name()?.to_string_lossy().into_owned();
        is_newer(&version).then(|| (version, dir.join(EXE_NAME)))
    });
    let elsewhere = || found.and_then(|exe| Some((version_of(&exe).filter(|version| is_newer(version))?, exe)));
    match downloaded.or_else(elsewhere) {
        Some((version, exe)) => Err(newer_there(&version, &exe.display().to_string())),
        None => Ok(()),
    }
}

pub async fn download(client: &reqwest::Client, name: &str) -> Result<Package, UserError> {
    download_from(client, DOWNLOADS, name).await
}

async fn download_from(client: &reqwest::Client, base: &str, name: &str) -> Result<Package, UserError> {
    pinned_sum(name)?;
    let bytes = get(client, &format!("{base}{VERSION}/{name}"), MAX_ZIP).await?;
    checked(name, bytes)
}

pub async fn install(app_dir: PathBuf) -> Result<PathBuf, UserError> {
    let there = app_dir.clone();
    tokio::task::spawn_blocking(move || refuse_older(locate::find_unset(Some(&there)).0.map(|(exe, _)| exe), &there.join(FOLDER)))
        .await
        .map_err(super::join_error)??;
    install_from(&client()?, DOWNLOADS, app_dir).await
}

async fn install_from(client: &reqwest::Client, base: &str, app_dir: PathBuf) -> Result<PathBuf, UserError> {
    let dir = app_dir.join(FOLDER).join(VERSION);
    let exe = dir.join(EXE_NAME);
    if exe.is_file() {
        return Ok(exe);
    }
    let archive_name = asset_name(VERSION, std::env::consts::OS, std::env::consts::ARCH)?;
    let package = download_from(client, base, &archive_name).await?;
    tokio::task::spawn_blocking(move || unpack(&package.bytes, &dir, &exe).map(|()| exe))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub fn client() -> Result<reqwest::Client, UserError> {
    let mut builder = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("Fuyu/", env!("CARGO_PKG_VERSION")));
    if let Some(proxy) = reqwest_proxy()? {
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(|error| UserError::new("http.client", "Could not set up the connection.").detail(error))
}

async fn get(client: &reqwest::Client, url: &str, limit: u64) -> Result<Vec<u8>, UserError> {
    let response = client.get(url).send().await.map_err(|error| UserError::new("net.unreachable", format!("Could not reach {}.", url)).arg("service", url).detail(error))?;
    if !response.status().is_success() {
        return Err(UserError::new("net.status", format!("{url} answered {}.", response.status())).arg("service", url).arg("status", response.status().as_u16()));
    }
    if response.content_length().is_some_and(|length| length > limit) {
        return Err(UserError::new("net.tooLarge", format!("{url} is larger than {limit} bytes.")).arg("service", url).arg("bytes", limit));
    }
    let bytes = response.bytes().await.map_err(|error| UserError::new("net.unreachable", format!("Could not reach {}.", url)).arg("service", url).detail(error))?;
    if bytes.len() as u64 > limit {
        return Err(UserError::new("net.tooLarge", format!("{url} is larger than {limit} bytes.")).arg("service", url).arg("bytes", limit));
    }
    Ok(bytes.to_vec())
}

fn asset_name(tag: &str, os: &str, arch: &str) -> Result<String, UserError> {
    let arch = match arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => return Err(UserError::new("ccConnect.arch", format!("cc-connect has no build for {other}.")).arg("arch", other)),
    };
    match os {
        "windows" => Ok(format!("cc-connect-{tag}-windows-{arch}.zip")),
        "macos" => Ok(format!("cc-connect-{tag}-darwin-{arch}.tar.gz")),
        other => Err(UserError::new("ccConnect.arch", format!("cc-connect has no build for {other}.")).arg("arch", other)),
    }
}

#[cfg(windows)]
fn unpack(bytes: &[u8], dir: &Path, exe: &Path) -> Result<(), UserError> {
    unpack_zip(bytes, dir, exe)
}

#[cfg(not(windows))]
fn unpack(bytes: &[u8], dir: &Path, exe: &Path) -> Result<(), UserError> {
    unpack_tar_gz(bytes, dir, exe)
}

#[cfg(any(windows, test))]
fn unpack_zip(zip: &[u8], dir: &Path, exe: &Path) -> Result<(), UserError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(|error| UserError::new("ccConnect.zip", "Could not read the cc-connect package.").detail(error))?;
    let index = (0..archive.len())
        .find(|&index| {
            archive
                .by_index(index)
                .is_ok_and(|file| file.is_file() && file.name().is_ok_and(|name| name.to_ascii_lowercase().ends_with(".exe")))
        })
        .ok_or_else(|| UserError::new("ccConnect.zipEmpty", "The cc-connect package has no program in it."))?;
    let file = archive.by_index(index).map_err(|error| UserError::new("ccConnect.zip", "Could not read the cc-connect package.").detail(error))?;
    if file.size() > MAX_EXE {
        return Err(UserError::new("ccConnect.zipLarge", "The cc-connect program is unusually large; gave up."));
    }
    write_program(file, dir, exe)
}

#[cfg(any(not(windows), test))]
fn unpack_tar_gz(tgz: &[u8], dir: &Path, exe: &Path) -> Result<(), UserError> {
    let unreadable = |error: io::Error| UserError::new("ccConnect.zip", "Could not read the cc-connect package.").detail(error);
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(Cursor::new(tgz)));
    for entry in archive.entries().map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path().map_err(unreadable)?.into_owned();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else { continue };
        if !is_tar_program(name) {
            continue;
        }
        if entry.size() > MAX_EXE {
            return Err(UserError::new("ccConnect.zipLarge", "The cc-connect program is unusually large; gave up."));
        }
        return write_program(entry, dir, exe);
    }
    Err(UserError::new("ccConnect.zipEmpty", "The cc-connect package has no program in it."))
}

#[cfg(any(not(windows), test))]
fn is_tar_program(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    (name == "cc-connect" || name.starts_with("cc-connect-"))
        && ![".md", ".txt", ".json", ".sha256", ".sig"].iter().any(|ext| lower.ends_with(ext))
}

fn write_program(reader: impl Read, dir: &Path, exe: &Path) -> Result<(), UserError> {
    fs::create_dir_all(dir).map_err(|error| UserError::new("file.create", format!("Could not create {}.", dir.display())).arg("path", dir.display().to_string()).detail(error))?;
    let part = exe.with_file_name(format!("{}.part", exe.file_name().map(|name| name.to_string_lossy()).unwrap_or_default()));
    let mut out = File::create(&part).map_err(|error| UserError::new("file.write", format!("Could not write {}.", part.display())).arg("path", part.display().to_string()).detail(error))?;
    io::copy(&mut reader.take(MAX_EXE), &mut out).map_err(|error| UserError::new("ccConnect.unpack", "Could not unpack cc-connect.").detail(error))?;
    drop(out);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&part, fs::Permissions::from_mode(0o755))
            .map_err(|error| UserError::new("file.write", format!("Could not write {}.", part.display())).arg("path", part.display().to_string()).detail(error))?;
    }
    fs::rename(&part, exe).map_err(|error| UserError::new("file.write", format!("Could not write {}.", exe.display())).arg("path", exe.display().to_string()).detail(error))
}

#[cfg(test)]
mod tests;

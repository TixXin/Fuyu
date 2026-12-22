use super::{asset_name, checked, client, install_from, is_newer, pinned_sum, refuse_older, unpack_tar_gz, unpack_zip, DOWNLOADS, EXE_NAME, PINNED, VERSION};
use std::{fs, io::Write};

fn wait_for<T>(work: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(work)
}

fn tarball(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    for (name, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, *data).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

#[test]
fn a_download_that_does_not_match_its_checksum_is_refused_and_leaves_no_file() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", server.local_addr().unwrap());
    let body = tarball(&[("cc-connect-v1.5.5", b"#!/bin/sh\necho swapped\n")]);
    let serving = std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        while !request.ends_with(b"\r\n\r\n") && std::io::Read::read(&mut stream, &mut byte).unwrap() == 1 {
            request.push(byte[0]);
        }
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
        stream.write_all(&body).unwrap();
        String::from_utf8(request).unwrap()
    });
    let dir = std::env::temp_dir().join(format!("fuyu-cc-connect-mismatch-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let direct = reqwest::Client::builder().no_proxy().build().unwrap();
    let error = wait_for(install_from(&direct, &base, dir.clone())).unwrap_err();
    assert_eq!(error.code(), "ccConnect.checksum");
    assert!(serving.join().unwrap().starts_with(&format!("GET /{VERSION}/cc-connect-{VERSION}-")), "the package was really fetched");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "nothing of the package stays behind");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_newer_cc_connect_is_kept_instead_of_the_pinned_one() {
    assert!(is_newer("cc-connect v1.5.6") && is_newer("v1.10.0") && is_newer("2.0.0-beta.1"));
    assert!(!is_newer(VERSION) && !is_newer("cc-connect v1.4.9") && !is_newer("dev") && !is_newer(""));
    let folder = std::env::temp_dir().join(format!("fuyu-cc-connect-newer-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("v1.4.0")).unwrap();
    fs::write(folder.join("v1.4.0").join(EXE_NAME), b"old").unwrap();
    fs::create_dir_all(folder.join("v99.0.0")).unwrap();
    assert!(refuse_older(None, &folder).is_ok(), "an empty folder is not an install");
    fs::write(folder.join("v99.0.0").join(EXE_NAME), b"new").unwrap();
    let error = refuse_older(None, &folder).unwrap_err();
    assert_eq!(error.code(), "ccConnect.newer");
    assert!(error.to_string().contains("v99.0.0"), "{error}");
    fs::remove_dir_all(folder.join("v99.0.0")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let exe = folder.join("on-path");
        for (version, refused) in [("v98.1.0", true), ("v1.2.0", false)] {
            fs::write(&exe, format!("#!/bin/sh\necho cc-connect {version}\n")).unwrap();
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(refuse_older(Some(exe.clone()), &folder).is_err(), refused, "{version}");
        }
    }
    let _ = fs::remove_dir_all(&folder);
}

#[test]
#[ignore = "downloads cc-connect from GitHub"]
fn downloads_the_pinned_release_and_it_runs() {
    let dir = std::env::temp_dir().join(format!("fuyu-cc-connect-install-{}", std::process::id()));
    let exe = wait_for(install_from(&client().unwrap(), DOWNLOADS, dir.clone())).unwrap();
    let version = std::process::Command::new(&exe).arg("--version").output().unwrap();
    assert!(String::from_utf8_lossy(&version.stdout).contains("cc-connect"), "{version:?}");
    assert_eq!(wait_for(install_from(&client().unwrap(), DOWNLOADS, dir.clone())).unwrap(), exe);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_release_archive_matches_os_and_cpu() {
    assert_eq!(asset_name("v1.5.0", "windows", "x86_64").unwrap(), "cc-connect-v1.5.0-windows-amd64.zip");
    assert_eq!(asset_name("v1.5.0", "windows", "aarch64").unwrap(), "cc-connect-v1.5.0-windows-arm64.zip");
    assert_eq!(asset_name("v1.5.2", "macos", "aarch64").unwrap(), "cc-connect-v1.5.2-darwin-arm64.tar.gz");
    assert_eq!(asset_name("v1.5.2", "macos", "x86_64").unwrap(), "cc-connect-v1.5.2-darwin-amd64.tar.gz");
    assert!(asset_name("v1.5.0", "windows", "x86").is_err());
    assert!(asset_name("v1.5.0", "freebsd", "x86_64").is_err());
}

#[test]
fn only_the_pinned_release_with_its_own_checksum_is_accepted() {
    for (os, arch) in [("windows", "x86_64"), ("windows", "aarch64"), ("macos", "x86_64"), ("macos", "aarch64")] {
        assert!(pinned_sum(&asset_name(VERSION, os, arch).unwrap()).is_ok(), "{os} {arch}");
    }
    for os in ["linux", "darwin"] {
        for arch in ["amd64", "arm64"] {
            assert!(pinned_sum(&format!("cc-connect-{VERSION}-{os}-{arch}.tar.gz")).is_ok(), "remote {os} {arch}");
        }
    }
    assert_eq!(pinned_sum("cc-connect-v1.6.0-windows-amd64.zip").unwrap_err().code(), "ccConnect.asset");
    assert_eq!(checked("cc-connect-v1.5.5-windows-amd64.zip", b"not the real package".to_vec()).err().unwrap().code(), "ccConnect.checksum");
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    assert!(PINNED.iter().all(|(_, sum)| sum.len() == 64 && *sum != empty));
}

#[test]
fn the_zip_s_exe_lands_as_cc_connect_exe() {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("README.md", zip::write::SimpleFileOptions::default()).unwrap();
    zip.start_file("cc-connect-v1.5.0-windows-amd64.exe", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(b"MZ program").unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let dir = std::env::temp_dir().join(format!("fuyu-cc-connect-unpack-{}", std::process::id()));
    let exe = dir.join("cc-connect.exe");
    unpack_zip(&bytes, &dir, &exe).unwrap();
    assert_eq!(fs::read(&exe).unwrap(), b"MZ program");
    assert!(!dir.join("cc-connect.exe.part").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_tarball_s_program_lands_as_executable_cc_connect() {
    let bytes = tarball(&[("README.md", b"hello"), ("cc-connect-v1.5.2-darwin-arm64", b"#!/bin/sh\necho ok\n")]);
    let dir = std::env::temp_dir().join(format!("fuyu-cc-connect-unpack-tgz-{}", std::process::id()));
    let exe = dir.join("cc-connect");
    unpack_tar_gz(&bytes, &dir, &exe).unwrap();
    assert_eq!(fs::read(&exe).unwrap(), b"#!/bin/sh\necho ok\n");
    assert!(!dir.join("cc-connect.part").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&exe).unwrap().permissions().mode() & 0o111, 0o111);
    }
    let _ = fs::remove_dir_all(&dir);
}

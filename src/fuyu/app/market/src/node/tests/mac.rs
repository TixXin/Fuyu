use std::{
    os::unix::fs::{PermissionsExt, symlink},
    process::Command,
};

use super::*;

#[tokio::test]
async fn unsigned_non_executable_and_linked_mac_programs_are_refused() {
    let setup = Setup::new();
    let server = Server::new([]);
    let mut program = vec![0; 128];
    program[..8].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe, 7, 0, 0, 1]);
    let mut pin = sample("1.0.0").0;
    pin.target = "darwin-x64";
    pin.file = format!("{}.tar.xz", pin.folder());
    pin.program_sha256 = files::sum_of(&program);
    let exe = setup.data.path().join(pin.member());
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, &program).unwrap();
    let path = setup.data.path().join(&pin.file);
    for (mode, why) in [(Some(0o755), Failure::Signature), (Some(0o600), Failure::Archive), (None, Failure::Archive)] {
        if let Some(mode) = mode {
            fs::set_permissions(&exe, fs::Permissions::from_mode(mode)).unwrap();
        } else {
            fs::remove_file(&exe).unwrap();
            symlink("../../other", &exe).unwrap();
        }
        let status = Command::new("/usr/bin/tar")
            .env("COPYFILE_DISABLE", "1")
            .current_dir(setup.data.path())
            .arg("-cJf").arg(&path).arg(pin.member())
            .status().unwrap();
        assert!(status.success());
        let seen = files::look(&path).unwrap();
        pin.sha256 = seen.sum;
        pin.size = seen.size;
        let runtime = setup.at(&pin, &server);
        assert_eq!(runtime.import(&path).await, Err(why));
        assert_eq!(runtime.program().await, Err(Failure::Missing));
    }
    assert!(server.requests().is_empty());
}

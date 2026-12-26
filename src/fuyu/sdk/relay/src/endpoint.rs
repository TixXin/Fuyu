use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const RECORD: &str = "relay.json";

/// Where the relay of one home folder meets the app of that home folder.
#[derive(Debug, Clone)]
pub struct Endpoint {
    pub home: PathBuf,
}

impl Endpoint {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    /// Written by the app when it starts, so the relay knows which program may answer.
    pub fn record_program(&self, program: &Path) -> io::Result<()> {
        fs::create_dir_all(&self.home)?;
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut record = json!({ "program": program.to_string_lossy() });
        #[cfg(target_os = "macos")]
        if let Some((pid, started)) = crate::os::running(std::process::id()) {
            record["pid"] = pid.into();
            record["started"] = started.into();
        }
        let temporary = self.home.join(format!("{RECORD}.tmp"));
        fs::write(&temporary, record.to_string())?;
        fs::rename(temporary, self.home.join(RECORD))
    }

    /// The program the app last recorded.
    pub fn program(&self) -> Option<PathBuf> {
        self.record()?["program"].as_str().map(PathBuf::from).filter(|path| path.is_absolute())
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn process(&self) -> Option<(u32, u64)> {
        let record = self.record()?;
        Some((record["pid"].as_u64()?.try_into().ok()?, record["started"].as_u64()?))
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn is_of_another_account(&self) -> bool {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(self.home.join(RECORD)).is_ok_and(|record| record.uid() != crate::os::current_uid())
    }

    fn record(&self) -> Option<Value> {
        let text = fs::read_to_string(self.home.join(RECORD)).ok()?;
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub(crate) fn key(&self, user: &str) -> String {
        use sha2::{Digest, Sha256};
        let home = self.home.to_string_lossy().replace('\\', "/");
        let home = home.trim_end_matches('/').to_lowercase();
        let digest = Sha256::digest(format!("{user}\n{home}").as_bytes());
        crate::message::hex(&digest.as_slice()[..16])
    }
}

/// The home folder of a relay copied to `<home>/bin/`; `None` for any other place.
pub fn home_of_program(program: &Path) -> Option<PathBuf> {
    let bin = program.parent()?;
    bin.file_name().filter(|name| name.eq_ignore_ascii_case("bin"))?;
    bin.parent().map(Path::to_path_buf)
}

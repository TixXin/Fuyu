use serde_json::Value;

pub const BACKUP_DIR: &str = "backups";
pub const PREFIX: &str = "pre-update-";
pub const MANIFEST_FILE: &str = "manifest.json";
pub const LOCAL_STORAGE_FILE: &str = "local-storage.json";
pub const FILES_DIR: &str = "files";
pub const SETTINGS_TIMES_FILE: &str = "settings-sync-meta.json";
pub const PENDING_FILE: &str = "restore-pending.json";
pub const MADE_BEFORE_SYNC: &str = "sync";

pub const ALLOWED_FILES: [&str; 14] = [
    "settings.json",
    "todos.json",
    "plugins.json",
    "dev-plugins.json",
    "file-shelf.json",
    "clipboard-history.json",
    "clipboard-history.db",
    "clipboard-links.json",
    "settings-window.json",
    "tray-icon.json",
    "desktop-forms.json",
    "ssh-tunnels.json",
    "agent-remote-hosts.json",
    "plugins-v3/plugins.yml",
];

pub const ALLOWED_DIRS: [&str; 5] = ["plugins-data", "plugins", "sound-packs", "pets", "fonts"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotManifest {
    pub version: u32,
    pub from_version: String,
    pub to_version: String,
    pub created_at: i64,
    pub local_storage: ManifestEntry,
    pub files: Vec<ManifestEntry>,
    pub skipped: Vec<String>,
    pub settings_times: Option<ManifestEntry>,
    pub keeps: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingRestore {
    pub id: String,
    pub prepared_at: Option<i64>,
    pub from_version: Option<String>,
    pub to_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotSummary {
    pub id: String,
    pub dir: String,
    pub from_version: String,
    pub to_version: String,
    pub created_at: i64,
    pub size: u64,
    pub files: usize,
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnapshotScan {
    pub snapshots: Vec<SnapshotSummary>,
    pub pending_restore: Option<String>,
    pub broken_files: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyReport {
    pub id: String,
    pub files: usize,
    pub bytes: u64,
}

pub fn is_backup_id(id: &str) -> bool {
    id.starts_with(PREFIX) && id.len() <= 120 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

pub fn safe_relative(path: &str) -> bool {
    if path.is_empty() || path.starts_with('/') || path.contains('\\') {
        return false;
    }
    if path.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        return false;
    }
    ALLOWED_FILES.contains(&path) || ALLOWED_DIRS.iter().any(|dir| path.starts_with(&format!("{dir}/")))
}

fn parse_entry(val: &Value) -> Option<ManifestEntry> {
    let obj = val.as_object()?;
    Some(ManifestEntry {
        path: obj.get("path")?.as_str()?.to_owned(),
        size: obj.get("size")?.as_u64()?,
        sha256: obj.get("sha256")?.as_str()?.to_owned(),
    })
}

pub fn parse_manifest(text: &str) -> Option<SnapshotManifest> {
    let val: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let obj = val.as_object()?;
    let version = u32::try_from(obj.get("version")?.as_u64()?).ok()?;
    if version != 1 {
        return None;
    }
    let local_storage = parse_entry(obj.get("localStorage")?)?;
    if local_storage.path != LOCAL_STORAGE_FILE {
        return None;
    }
    let files = obj.get("files")?.as_array()?.iter().map(parse_entry).collect::<Option<Vec<_>>>()?;
    if !files.iter().all(|e| safe_relative(&e.path)) {
        return None;
    }
    let settings_times = match obj.get("settingsTimes") {
        None | Some(Value::Null) => None,
        Some(raw) => {
            let entry = parse_entry(raw)?;
            if entry.path != SETTINGS_TIMES_FILE {
                return None;
            }
            Some(entry)
        }
    };
    let skipped = obj
        .get("skipped")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    Some(SnapshotManifest {
        version,
        from_version: obj.get("fromVersion")?.as_str()?.to_owned(),
        to_version: obj.get("toVersion")?.as_str()?.to_owned(),
        created_at: obj.get("createdAt")?.as_i64()?,
        local_storage,
        files,
        skipped,
        settings_times,
        keeps: obj.get("keeps").and_then(Value::as_str).map(str::to_owned),
    })
}

pub fn parse_pending_restore(text: &str) -> Option<PendingRestore> {
    let val: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let obj = val.as_object()?;
    let id = obj.get("id")?.as_str()?.to_owned();
    if !is_backup_id(&id) {
        return None;
    }
    Some(PendingRestore {
        id,
        prepared_at: obj.get("preparedAt").and_then(Value::as_i64),
        from_version: obj.get("fromVersion").and_then(Value::as_str).map(str::to_owned),
        to_version: obj.get("toVersion").and_then(Value::as_str).map(str::to_owned),
    })
}

pub fn summarize(id: &str, dir: &str, manifest: &SnapshotManifest) -> SnapshotSummary {
    let files_size: u64 = manifest.files.iter().map(|e| e.size).sum();
    SnapshotSummary {
        id: id.to_owned(),
        dir: dir.to_owned(),
        from_version: manifest.from_version.clone(),
        to_version: manifest.to_version.clone(),
        created_at: manifest.created_at,
        size: manifest.local_storage.size + files_size,
        files: manifest.files.len(),
        skipped: manifest.skipped.clone(),
    }
}

pub fn is_broken_plugins_file(name: &str) -> bool {
    name.starts_with("plugins.broken-") && name.ends_with(".json")
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            buf: [0u8; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().take(16).enumerate() {
            *slot = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for (&k, &wi) in K.iter().zip(&w) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(k).wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(delta);
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize_hex(mut self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let bit_len = self.total_bits;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = Vec::with_capacity(64);
        for word in self.state {
            for byte in word.to_be_bytes() {
                out.push(HEX[(byte >> 4) as usize]);
                out.push(HEX[(byte & 0x0f) as usize]);
            }
        }
        String::from_utf8(out).unwrap_or_default()
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize_hex()
}

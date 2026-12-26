use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use serde_json::Value;

use crate::profile;
use crate::services::{Fs, Pacer, Timer, decode_base64, fs_read_req};
use crate::settings_backup::{
    APP_NAME, APP_NAMES, BackupProblem, ParsedSettingsBackup, is_backup_key, is_switch_bearing_key,
    renamed_key, switches_from_backup,
};

pub const CHUNK_BYTES: u64 = 64 * 1024;
pub const MAX_SETTINGS_IMPORT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SWITCH_VAL_BYTES: usize = 256 * 1024;
const MAX_KEY_BYTES: usize = 2048;
const MAX_DEPTH: usize = 64;

pub enum PacedJsonOutcome {
    Settings(Result<ParsedSettingsBackup, BackupProblem>),
    DetectedProfile { size: u64 },
}

pub fn take_chunk_bytes(got: &Value) -> Result<(Vec<u8>, u64), Failure> {
    let size = got.get("size").and_then(Value::as_u64).unwrap_or(0);
    let Some(map) = got.get("content").and_then(Value::as_object) else {
        return Err(Failure::new("corrupt-read", "corrupt-read"));
    };
    if let Some(b64) = map.get("bytes").and_then(Value::as_str) {
        let bytes = decode_base64(b64).ok_or_else(|| Failure::new("corrupt-read", "corrupt-read"))?;
        return Ok((bytes, size));
    }
    if let Some(text) = map.get("text").and_then(Value::as_str) {
        return Ok((text.as_bytes().to_vec(), size));
    }
    Err(Failure::new("corrupt-read", "corrupt-read"))
}

struct JsonStream<'a> {
    fs: &'a Arc<dyn Fs>,
    pacer: Pacer,
    path: &'a str,
    file_offset: u64,
    file_size: Option<u64>,
    buf: Vec<u8>,
    pos: usize,
    eof: bool,
    step_bytes: usize,
}

impl<'a> JsonStream<'a> {
    fn new(fs: &'a Arc<dyn Fs>, timer: &Arc<dyn Timer>, path: &'a str) -> Self {
        Self {
            fs,
            pacer: Pacer::new(Arc::clone(timer)),
            path,
            file_offset: 0,
            file_size: None,
            buf: Vec::new(),
            pos: 0,
            eof: false,
            step_bytes: 0,
        }
    }

    async fn fill(&mut self) -> Result<(), Failure> {
        if self.eof {
            return Ok(());
        }
        if self.pos > 0 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
        let got = self.fs.read(Caller::default(), fs_read_req(self.path, self.file_offset, CHUNK_BYTES)).await?;
        let (chunk, size) = take_chunk_bytes(&got)?;
        self.file_size = Some(size);
        if size > MAX_SETTINGS_IMPORT_BYTES {
            return Err(Failure::new("settings-too-large", "settings-too-large"));
        }
        if chunk.is_empty() {
            self.eof = true;
            return Ok(());
        }
        let len = chunk.len();
        self.file_offset = self.file_offset.saturating_add(len as u64);
        self.buf.extend_from_slice(&chunk);
        if self.file_offset >= size {
            self.eof = true;
        }
        self.pacer.spend(len).await;
        Ok(())
    }

    async fn ensure(&mut self, needed: usize) -> Result<(), Failure> {
        while self.buf.len() - self.pos < needed && !self.eof {
            self.fill().await?;
        }
        Ok(())
    }

    async fn tick(&mut self, n: usize) {
        self.step_bytes += n;
        if self.step_bytes >= 32 * 1024 {
            let spent = std::mem::take(&mut self.step_bytes);
            self.pacer.spend(spent).await;
        }
    }

    async fn peek(&mut self) -> Result<Option<u8>, Failure> {
        if self.pos >= self.buf.len() {
            self.fill().await?;
        }
        Ok(self.buf.get(self.pos).copied())
    }

    async fn next_byte(&mut self) -> Result<Option<u8>, Failure> {
        let b = self.peek().await?;
        if b.is_some() {
            self.pos += 1;
            self.tick(1).await;
        }
        Ok(b)
    }

    async fn skip_bom(&mut self) -> Result<(), Failure> {
        self.ensure(3).await?;
        if self.buf.len() - self.pos >= 3 && &self.buf[self.pos..self.pos + 3] == b"\xef\xbb\xbf" {
            self.pos += 3;
        }
        Ok(())
    }

    async fn skip_ws(&mut self) -> Result<Option<u8>, Failure> {
        loop {
            while self.pos < self.buf.len() {
                let b = self.buf[self.pos];
                if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                    self.pos += 1;
                } else {
                    return Ok(Some(b));
                }
            }
            if self.eof {
                return Ok(None);
            }
            self.fill().await?;
        }
    }

    async fn read_hex4(&mut self) -> Result<Option<u16>, Failure> {
        let mut val = 0u16;
        for _ in 0..4 {
            let Some(b) = self.next_byte().await? else {
                return Ok(None);
            };
            let d = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return Ok(None),
            };
            val = (val << 4) | u16::from(d);
        }
        Ok(Some(val))
    }

    async fn read_string(&mut self, max_keep: usize) -> Result<Option<(String, bool)>, Failure> {
        if self.next_byte().await? != Some(b'"') {
            return Ok(None);
        }
        let mut out: Vec<u8> = Vec::new();
        let mut truncated = false;
        loop {
            while self.pos < self.buf.len() {
                let start = self.pos;
                while self.pos < self.buf.len() {
                    let b = self.buf[self.pos];
                    if b == b'"' || b == b'\\' || b < 0x20 || b >= 0x80 {
                        break;
                    }
                    self.pos += 1;
                }
                if self.pos > start {
                    let slice = &self.buf[start..self.pos];
                    let len = slice.len();
                    if !truncated {
                        if out.len() + len <= max_keep {
                            out.extend_from_slice(slice);
                        } else {
                            truncated = true;
                            out.clear();
                        }
                    }
                    self.tick(len).await;
                }
                if self.pos >= self.buf.len() {
                    break;
                }
                let b = self.buf[self.pos];
                if b < 0x20 {
                    return Ok(None);
                }
                if b == b'"' {
                    self.pos += 1;
                    let text = if truncated {
                        String::new()
                    } else {
                        match String::from_utf8(out) {
                            Ok(s) => s,
                            Err(_) => return Ok(None),
                        }
                    };
                    return Ok(Some((text, truncated)));
                }
                if b >= 0x80 {
                    let width = if b & 0xe0 == 0xc0 {
                        2
                    } else if b & 0xf0 == 0xe0 {
                        3
                    } else if b & 0xf8 == 0xf0 {
                        4
                    } else {
                        return Ok(None);
                    };
                    self.ensure(width).await?;
                    if self.buf.len() - self.pos < width {
                        return Ok(None);
                    }
                    let seq = &self.buf[self.pos..self.pos + width];
                    if std::str::from_utf8(seq).is_err() {
                        return Ok(None);
                    }
                    if !truncated {
                        if out.len() + width <= max_keep {
                            out.extend_from_slice(seq);
                        } else {
                            truncated = true;
                            out.clear();
                        }
                    }
                    self.pos += width;
                    self.tick(width).await;
                    continue;
                }
                self.pos += 1;
                let Some(esc) = self.next_byte().await? else {
                    return Ok(None);
                };
                let ch = match esc {
                    b'"' => '"',
                    b'\\' => '\\',
                    b'/' => '/',
                    b'b' => '\u{0008}',
                    b'f' => '\u{000c}',
                    b'n' => '\n',
                    b'r' => '\r',
                    b't' => '\t',
                    b'u' => {
                        let Some(u1) = self.read_hex4().await? else {
                            return Ok(None);
                        };
                        if (0xd800..=0xdbff).contains(&u1) {
                            if self.next_byte().await? != Some(b'\\') || self.next_byte().await? != Some(b'u') {
                                return Ok(None);
                            }
                            let Some(u2) = self.read_hex4().await? else {
                                return Ok(None);
                            };
                            if !(0xdc00..=0xdfff).contains(&u2) {
                                return Ok(None);
                            }
                            let cp = 0x10000 + ((u32::from(u1 - 0xd800)) << 10) + u32::from(u2 - 0xdc00);
                            let Some(c) = char::from_u32(cp) else {
                                return Ok(None);
                            };
                            c
                        } else if (0xdc00..=0xdfff).contains(&u1) {
                            return Ok(None);
                        } else {
                            let Some(c) = char::from_u32(u32::from(u1)) else {
                                return Ok(None);
                            };
                            c
                        }
                    }
                    _ => return Ok(None),
                };
                if !truncated {
                    let mut tmp = [0u8; 4];
                    let enc = ch.encode_utf8(&mut tmp);
                    if out.len() + enc.len() <= max_keep {
                        out.extend_from_slice(enc.as_bytes());
                    } else {
                        truncated = true;
                        out.clear();
                    }
                }
            }
            if self.eof && self.pos >= self.buf.len() {
                return Ok(None);
            }
            self.fill().await?;
        }
    }

    async fn expect_exact(&mut self, lit: &[u8]) -> Result<bool, Failure> {
        for &want in lit {
            if self.next_byte().await? != Some(want) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn read_number_text(&mut self) -> Result<Option<String>, Failure> {
        let mut s = String::new();
        while let Some(b) = self.peek().await? {
            if matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') {
                self.pos += 1;
                if s.len() > 512 {
                    return Ok(None);
                }
                s.push(b as char);
            } else {
                break;
            }
        }
        if serde_json::from_str::<serde_json::Number>(&s).is_ok() {
            Ok(Some(s))
        } else {
            Ok(None)
        }
    }

    async fn skip_value(&mut self, depth: usize) -> Result<bool, Failure> {
        if depth > MAX_DEPTH {
            return Ok(false);
        }
        let Some(b) = self.skip_ws().await? else {
            return Ok(false);
        };
        match b {
            b'"' => Ok(self.read_string(0).await?.is_some()),
            b't' => self.expect_exact(b"true").await,
            b'f' => self.expect_exact(b"false").await,
            b'n' => self.expect_exact(b"null").await,
            b'-' | b'0'..=b'9' => Ok(self.read_number_text().await?.is_some()),
            b'[' => {
                let _ = self.next_byte().await?;
                if self.skip_ws().await? == Some(b']') {
                    let _ = self.next_byte().await?;
                    return Ok(true);
                }
                loop {
                    if !Box::pin(self.skip_value(depth + 1)).await? {
                        return Ok(false);
                    }
                    match self.skip_ws().await? {
                        Some(b',') => {
                            let _ = self.next_byte().await?;
                        }
                        Some(b']') => {
                            let _ = self.next_byte().await?;
                            return Ok(true);
                        }
                        _ => return Ok(false),
                    }
                }
            }
            b'{' => {
                let _ = self.next_byte().await?;
                if self.skip_ws().await? == Some(b'}') {
                    let _ = self.next_byte().await?;
                    return Ok(true);
                }
                loop {
                    if self.skip_ws().await? != Some(b'"') || self.read_string(0).await?.is_none() {
                        return Ok(false);
                    }
                    if self.skip_ws().await? != Some(b':') {
                        return Ok(false);
                    }
                    let _ = self.next_byte().await?;
                    if !Box::pin(self.skip_value(depth + 1)).await? {
                        return Ok(false);
                    }
                    match self.skip_ws().await? {
                        Some(b',') => {
                            let _ = self.next_byte().await?;
                        }
                        Some(b'}') => {
                            let _ = self.next_byte().await?;
                            return Ok(true);
                        }
                        _ => return Ok(false),
                    }
                }
            }
            _ => Ok(false),
        }
    }
}

pub async fn parse_settings_or_detect_profile(
    fs: &Arc<dyn Fs>,
    timer: &Arc<dyn Timer>,
    path: &str,
) -> Result<PacedJsonOutcome, Failure> {
    let mut stream = JsonStream::new(fs, timer, path);
    stream.skip_bom().await?;
    let Some(first) = stream.skip_ws().await? else {
        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
    };
    if first != b'{' {
        let valid = stream.skip_value(0).await? && stream.skip_ws().await?.is_none();
        let problem = if valid { BackupProblem::NotBackup } else { BackupProblem::NotJson };
        return Ok(PacedJsonOutcome::Settings(Err(problem)));
    }
    let _ = stream.next_byte().await?;

    let mut format_tag: Option<String> = None;
    let mut app: Option<String> = None;
    let mut version: Option<f64> = None;
    let mut exported_at = String::new();
    let mut saw_keys_obj = false;
    let mut legacy_renamed = false;
    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    let mut direct_keys: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

    if stream.skip_ws().await? == Some(b'}') {
        let _ = stream.next_byte().await?;
    } else {
        loop {
            if stream.skip_ws().await? != Some(b'"') {
                return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
            }
            let Some((top_key, key_trunc)) = stream.read_string(MAX_KEY_BYTES).await? else {
                return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
            };
            if stream.skip_ws().await? != Some(b':') {
                return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
            }
            let _ = stream.next_byte().await?;
            let Some(val_start) = stream.skip_ws().await? else {
                return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
            };
            match if key_trunc { "" } else { top_key.as_str() } {
                "format" if val_start == b'"' => {
                    let Some((s, trunc)) = stream.read_string(64).await? else {
                        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                    };
                    if !trunc {
                        format_tag = Some(s);
                    }
                }
                "app" if val_start == b'"' => {
                    let Some((s, trunc)) = stream.read_string(64).await? else {
                        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                    };
                    if !trunc {
                        app = Some(s);
                    }
                }
                "exportedAt" if val_start == b'"' => {
                    let Some((s, trunc)) = stream.read_string(128).await? else {
                        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                    };
                    if !trunc {
                        exported_at = s;
                    }
                }
                "version" if matches!(val_start, b'-' | b'0'..=b'9') => {
                    let Some(num_text) = stream.read_number_text().await? else {
                        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                    };
                    version = serde_json::from_str::<serde_json::Number>(&num_text).ok().and_then(|n| n.as_f64());
                }
                "keys" if val_start == b'{' => {
                    saw_keys_obj = true;
                    let _ = stream.next_byte().await?;
                    if stream.skip_ws().await? == Some(b'}') {
                        let _ = stream.next_byte().await?;
                    } else {
                        loop {
                            if stream.skip_ws().await? != Some(b'"') {
                                return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                            }
                            let Some((stored, sk_trunc)) = stream.read_string(MAX_KEY_BYTES).await? else {
                                return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                            };
                            if stream.skip_ws().await? != Some(b':') {
                                return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                            }
                            let _ = stream.next_byte().await?;
                            let Some(vb) = stream.skip_ws().await? else {
                                return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                            };
                            if vb == b'"' && !sk_trunc {
                                let mapped = renamed_key(&stored);
                                let canonical = mapped.as_deref().unwrap_or(stored.as_str());
                                if is_backup_key(canonical) {
                                    let keep_cap = if is_switch_bearing_key(canonical) { MAX_SWITCH_VAL_BYTES } else { 0 };
                                    let Some((val_str, _)) = stream.read_string(keep_cap).await? else {
                                        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                                    };
                                    if mapped.is_some() {
                                        legacy_renamed = true;
                                        if !direct_keys.contains(canonical) {
                                            keys.insert(canonical.to_owned(), val_str);
                                        }
                                    } else {
                                        direct_keys.insert(canonical.to_owned());
                                        keys.insert(canonical.to_owned(), val_str);
                                    }
                                } else if stream.read_string(0).await?.is_none() {
                                    return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                                }
                            } else if !stream.skip_value(1).await? {
                                return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                            }
                            match stream.skip_ws().await? {
                                Some(b',') => {
                                    let _ = stream.next_byte().await?;
                                }
                                Some(b'}') => {
                                    let _ = stream.next_byte().await?;
                                    break;
                                }
                                _ => return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson))),
                            }
                        }
                    }
                }
                _ => {
                    if !stream.skip_value(1).await? {
                        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
                    }
                }
            }
            match stream.skip_ws().await? {
                Some(b',') => {
                    let _ = stream.next_byte().await?;
                }
                Some(b'}') => {
                    let _ = stream.next_byte().await?;
                    break;
                }
                _ => return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson))),
            }
        }
    }

    if stream.skip_ws().await?.is_some() {
        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotJson)));
    }
    if format_tag.as_deref() == Some(profile::FORMAT) {
        return Ok(PacedJsonOutcome::DetectedProfile { size: stream.file_size.unwrap_or(stream.file_offset) });
    }
    let Some(app_name) = app.as_deref() else {
        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotBackup)));
    };
    if !APP_NAMES.contains(&app_name) || !saw_keys_obj {
        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NotBackup)));
    }
    match version {
        Some(v) if v <= 1.0 => {}
        _ => return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::NewerVersion))),
    }
    if keys.is_empty() {
        return Ok(PacedJsonOutcome::Settings(Err(BackupProblem::Empty)));
    }
    let legacy_format = app_name != APP_NAME || legacy_renamed;
    let switches = switches_from_backup(&keys);
    Ok(PacedJsonOutcome::Settings(Ok(ParsedSettingsBackup {
        exported_at,
        legacy_format,
        keys,
        switches,
    })))
}

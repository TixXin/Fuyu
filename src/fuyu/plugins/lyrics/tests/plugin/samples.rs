use std::fmt::Write;

use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_contracts_media::lyrics::Line;
use lyrics::format::{krc, qrc_cipher};
use lyrics::inflate::adler;

pub const LINES: &str = "[00:10.00]灯塔数着夜里的船\n[00:14.00]潮水把脚印还给沙滩\n[00:18.00]明早还要煮一壶茶\n";
pub const KRC: &str =
    "[ti:渡口]\n[ar:阿禾]\n[total:200000]\n[10000,3000]<0,1500,0>灯塔数着<1500,1500,0>夜里的船\n[14000,3000]<0,3000,0>潮水把脚印还给沙滩\n";

pub fn stored(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut pieces = bytes.chunks(0xffff).peekable();
    while let Some(piece) = pieces.next() {
        let length = piece.len() as u16;
        out.push(u8::from(pieces.peek().is_none()));
        out.extend(length.to_le_bytes());
        out.extend((!length).to_le_bytes());
        out.extend(piece);
    }
    out.extend(adler(bytes).to_be_bytes());
    out
}

pub fn krc_file(text: &str) -> Vec<u8> {
    [b"krc1".as_slice(), &krc::masked(&stored(text.as_bytes()))].concat()
}

pub fn krc_download(text: &str) -> String {
    STANDARD.encode(krc_file(text))
}

pub fn qrc_hex(text: &str) -> String {
    let mut packed = stored(text.as_bytes());
    packed.resize(packed.len().next_multiple_of(8), 0);
    let mut keys = qrc_cipher::KEYS.map(|(key, decrypt)| (key, !decrypt));
    keys.reverse();
    qrc_cipher::crypt(&packed, keys).iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02X}");
        hex
    })
}

pub fn shown(lines: &[Line]) -> Vec<String> {
    let line = |line: &Line| {
        let mut out = format!("{}", line.from_ms);
        if let Some(until) = line.until_ms {
            let _ = write!(out, "-{until}");
        }
        let _ = write!(out, " {}", line.text);
        for word in &line.words {
            let _ = write!(out, " <{}-{} {}>", word.from_ms, word.until_ms, word.text);
        }
        if !line.translation.is_empty() {
            let _ = write!(out, " | {}", line.translation);
        }
        out
    };
    lines.iter().map(line).collect()
}

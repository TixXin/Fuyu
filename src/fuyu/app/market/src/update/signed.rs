use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};

pub(super) const MOST: u64 = 300 * 1024 * 1024;
const PIECE: usize = 256 << 10;

fn text(encoded: &str) -> Result<String, String> {
    let bytes = STANDARD.decode(encoded.trim()).map_err(|error| format!("not base64: {error}"))?;
    String::from_utf8(bytes).map_err(|_| "not text".to_owned())
}

fn decoded(signature: &str) -> Result<Signature, String> {
    Signature::decode(&text(signature)?).map_err(|error| format!("not a signature: {error}"))
}

fn names(signature: &Signature, version: &str) -> Result<(), String> {
    let mut signed = signature.trusted_comment().split_whitespace().filter_map(|part| part.strip_prefix("version:"));
    match (signed.next(), signed.next()) {
        (Some(only), None) if only == version => Ok(()),
        (Some(other), None) => Err(format!("the package is signed for {other}, not {version}")),
        _ => Err("the signature does not name one version".to_owned()),
    }
}

pub fn check_comment(signature: &str, version: &str) -> Result<(), String> {
    names(&decoded(signature)?, version)
}

fn matching(file: &Path, signature: &str, public_key: &str) -> Result<Signature, String> {
    let key = PublicKey::decode(&text(public_key)?).map_err(|error| format!("not a public key: {error}"))?;
    let signature = decoded(signature)?;
    let unread = |error: io::Error| format!("the package cannot be read: {error}");
    let unmatched = |error: minisign_verify::Error| format!("the signature does not match: {error}");
    let mut verifier = key.verify_stream(&signature).map_err(unmatched)?;
    let mut package = File::open(file).map_err(unread)?;
    let (mut piece, mut size) = (vec![0; PIECE], 0);
    loop {
        let read = match package.read(&mut piece) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            read => read.map_err(unread)?,
        };
        if read == 0 {
            break;
        }
        size += read as u64;
        if size > MOST {
            return Err("the package is too large".to_owned());
        }
        verifier.update(&piece[..read]);
    }
    verifier.finalize().map_err(unmatched)?;
    Ok(signature)
}

pub fn verify(file: &Path, signature: &str, public_key: &str, version: &str) -> Result<(), String> {
    names(&matching(file, signature, public_key)?, version)
}

pub fn verify_older(file: &Path, signature: &str, public_key: &str, version: &str) -> Result<(), String> {
    let signature = matching(file, signature, public_key)?;
    match signature.trusted_comment().split_whitespace().find_map(|part| part.strip_prefix("version:")) {
        Some(other) if other != version => Err(format!("the package is signed for {other}, not {version}")),
        _ => Ok(()),
    }
}

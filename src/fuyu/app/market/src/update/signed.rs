use std::{io::Read, path::Path};

use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};

pub(super) const MOST: u64 = 300 * 1024 * 1024;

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

pub fn verify(file: &Path, signature: &str, public_key: &str, version: &str) -> Result<(), String> {
    let key = PublicKey::decode(&text(public_key)?).map_err(|error| format!("not a public key: {error}"))?;
    let signature = decoded(signature)?;
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .and_then(|file| file.take(MOST + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("the package cannot be read: {error}"))?;
    if bytes.len() as u64 > MOST {
        return Err("the package is too large".to_owned());
    }
    key.verify(&bytes, &signature, true).map_err(|error| format!("the signature does not match: {error}"))?;
    names(&signature, version)
}

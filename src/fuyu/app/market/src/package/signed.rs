use serde::Deserialize;

use crate::market::sign::{Key, Signature, sha256, signer};

pub const FILE: &str = "fuyu-signature.json";
const FORMAT: u32 = 1;
const DIGEST: &str = "fuyu-package-digest/1";
const SIGNED: &str = "fuyu-package-signature/1";
const MARKET: &str = "market";

#[derive(Deserialize)]
struct Signed {
    format: u32,
    name: String,
    version: String,
    digest: String,
    signatures: Vec<ByRole>,
}

#[derive(Deserialize)]
struct ByRole {
    role: String,
    #[serde(flatten)]
    signature: Signature,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vouched {
    pub id: String,
    pub version: String,
}

pub fn digest(files: &[(String, String)]) -> String {
    let mut lines: Vec<(&str, String)> = files
        .iter()
        .filter(|(name, _)| name != FILE)
        .map(|(name, sum)| (name.as_str(), format!("{sum} {name}\n")))
        .collect();
    lines.sort();
    let lines: String = lines.into_iter().map(|(_, line)| line).collect();
    sha256(format!("{DIGEST}\n{lines}").as_bytes())
}

pub fn by_the_market(file: &[u8], digest: &str, keys: &[Key]) -> Option<Vouched> {
    let signed: Signed = serde_json::from_slice(file).ok()?;
    let one_line = |text: &str| !text.is_empty() && !text.contains(['\n', '\r']);
    if signed.format != FORMAT || signed.digest != digest || !one_line(&signed.name) || !one_line(&signed.version) {
        return None;
    }
    let text = [SIGNED, MARKET, &signed.name, &signed.version, digest].join("\n");
    let by_market = signed.signatures.into_iter().filter(|one| one.role == MARKET);
    let signatures: Vec<Signature> = by_market.map(|one| one.signature).collect();
    signer(text.as_bytes(), &signatures, keys)?;
    Some(Vouched { id: signed.name, version: signed.version })
}

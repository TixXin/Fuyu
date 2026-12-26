use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use zeroize::Zeroizing;

use app_system_base::Result;

use super::cipher::{Private, SECRET_LENGTH};

const COORDINATES: usize = 64;

fn bytes(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    URL_SAFE_NO_PAD.decode(text).ok().map(Zeroizing::new)
}

pub(super) fn write(key: &Private) -> Result<Zeroizing<String>> {
    let mut whole = Zeroizing::new(Vec::with_capacity(SECRET_LENGTH + COORDINATES));
    whole.extend_from_slice(&key.secret()?);
    whole.extend_from_slice(&key.public()[1..]);
    Ok(Zeroizing::new(URL_SAFE_NO_PAD.encode(&*whole)))
}

pub(super) fn read(text: &str) -> Option<Private> {
    let whole = if text.starts_with('{') {
        from_jwk(text)?
    } else {
        bytes(text)?
    };
    if whole.len() != SECRET_LENGTH + COORDINATES {
        return None;
    }
    let (secret, coordinates) = whole.split_at(SECRET_LENGTH);
    Private::read(secret).filter(|key| key.public()[1..] == *coordinates)
}

pub(super) fn holds_one(text: &str) -> bool {
    read(text).is_some() || serde_json::from_str(text).is_ok_and(|value| has_one(&value))
}

fn has_one(value: &Value) -> bool {
    match value {
        Value::String(text) => read(text).is_some(),
        Value::Array(all) => all.iter().any(has_one),
        Value::Object(all) => all.contains_key("privateJwk") || all.values().any(has_one),
        _ => false,
    }
}

fn from_jwk(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    let kept: Value = serde_json::from_str(text).ok()?;
    let jwk = &kept["privateJwk"];
    if jwk["kty"] != "EC" || jwk["crv"] != "P-256" {
        return None;
    }
    let mut whole = Zeroizing::new(Vec::with_capacity(SECRET_LENGTH + COORDINATES));
    for part in ["d", "x", "y"] {
        let part = bytes(jwk[part].as_str()?).filter(|part| part.len() == SECRET_LENGTH)?;
        whole.extend_from_slice(&part);
    }
    let public = bytes(kept["publicKey"].as_str()?)?;
    let same = public.first() == Some(&4) && public[1..] == whole[SECRET_LENGTH..];
    same.then_some(whole)
}

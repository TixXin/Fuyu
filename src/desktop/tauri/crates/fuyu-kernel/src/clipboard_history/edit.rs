use super::store::hash_bytes;

pub fn text_hash(text: &str) -> String {
    hash_bytes([b"text:", text.as_bytes()].concat().as_slice())
}

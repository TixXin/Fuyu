use std::collections::BTreeSet;

const MARK: &[u8] = b"fuyu-use\x01";

pub(super) fn services(wasm: &[u8]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = wasm;
    while let Some(at) = rest.windows(MARK.len()).position(|part| part == MARK) {
        rest = &rest[at + MARK.len()..];
        let Some(end) = rest.iter().take(256).position(|&byte| byte == 1) else { continue };
        if let Ok(name) = std::str::from_utf8(&rest[..end])
            && !name.is_empty()
        {
            found.insert(name.to_owned());
        }
    }
    found
}

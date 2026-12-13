use serde_json::Value;

use super::peers::Peer;

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::sync::lan::clip::{offer, text_of, wanted, MAX_TEXT_BYTES};

pub(crate) fn receive(from: &Peer, item: &Value) -> Result<(), String> {
    let text = text_of(item).ok_or("not a text clip")?;
    crate::clipboard_history::actions::add_from_device(text.to_string(), &from.name)
}

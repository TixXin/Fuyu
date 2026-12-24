use std::sync::Arc;

use fuyu_system_net::net::Net;

use super::{Ask, OWN_NAME, send};
use crate::format::{MAX_TEXT_BYTES, ttml};
use crate::found::Found;

const BASE: &str = "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/main/ncm-lyrics";
const TIMEOUT_MS: u32 = 4_000;

pub async fn fetch(net: &Arc<dyn Net>, song: u64) -> Option<Found> {
    let ask = Ask { timeout_ms: TIMEOUT_MS, ..Ask::new("AMLL", format!("{BASE}/{song}.ttml")).named(OWN_NAME) };
    let reply = send(net, ask).await.ok()?;
    if reply.status != 200 || reply.body.len() > MAX_TEXT_BYTES {
        return None;
    }
    ttml::read(&reply.body)
}

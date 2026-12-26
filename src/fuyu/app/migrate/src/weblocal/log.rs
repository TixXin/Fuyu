use crate::weblocal::bytes::{le32, unmask_crc};
use crate::weblocal::Error;

const BLOCK: usize = 32 * 1024;
const HEADER: usize = 7;

const FULL: u8 = 1;
const FIRST: u8 = 2;
const MIDDLE: u8 = 3;
const LAST: u8 = 4;

#[derive(Debug)]
pub struct Records {
    pub records: Vec<Vec<u8>>,
    pub torn_tail: bool,
}

pub fn records(data: &[u8]) -> Result<Records, Error> {
    let mut out = Records { records: Vec::new(), torn_tail: false };
    let mut pending: Option<Vec<u8>> = None;
    for (index, block) in data.chunks(BLOCK).enumerate() {
        let start = index * BLOCK;
        let short = block.len() < BLOCK;
        let mut at = 0;
        while at + HEADER <= block.len() {
            let stored = le32(&block[at..]);
            let len = usize::from(u16::from_le_bytes([block[at + 4], block[at + 5]]));
            let kind = block[at + 6];
            if kind == 0 && len == 0 {
                if block[at..].iter().any(|&byte| byte != 0) {
                    return Err(Error::corrupt("log has data after an empty header"));
                }
                at = block.len();
                break;
            }
            let end = at + HEADER + len;
            if end > block.len() {
                if short && end <= BLOCK && (FULL..=LAST).contains(&kind) {
                    out.torn_tail = true;
                    return Ok(out);
                }
                return Err(Error::corrupt("log record is longer than its block"));
            }
            if unmask_crc(stored) != crc32c::crc32c(&block[at + 6..end]) {
                if data[start + end..].iter().all(|&byte| byte == 0) {
                    out.torn_tail = true;
                    return Ok(out);
                }
                return Err(Error::corrupt("log record checksum does not match before the end"));
            }
            let payload = &block[at + HEADER..end];
            let open = pending.as_ref().is_some_and(|record| !record.is_empty());
            match kind {
                FULL if !open => {
                    out.records.push(payload.to_vec());
                    pending = None;
                }
                FIRST if !open => pending = Some(payload.to_vec()),
                MIDDLE => pending.as_mut().ok_or_else(|| Error::corrupt("log record has no first part"))?.extend_from_slice(payload),
                LAST => {
                    let mut record = pending.take().ok_or_else(|| Error::corrupt("log record has no first part"))?;
                    record.extend_from_slice(payload);
                    out.records.push(record);
                }
                FULL | FIRST => return Err(Error::corrupt("log record has no last part")),
                _ => return Err(Error::corrupt("log record type is unknown")),
            }
            at = end;
        }
        if short && block[at..].iter().any(|&byte| byte != 0) {
            out.torn_tail = true;
        }
    }
    out.torn_tail |= pending.is_some();
    Ok(out)
}

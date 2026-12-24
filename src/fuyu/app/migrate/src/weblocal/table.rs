use crate::weblocal::bytes::{le32, le64, unmask_crc, Reader};
use crate::weblocal::Error;

const FOOTER: usize = 48;
const MAGIC: u64 = 0xdb47_7524_8b80_fb57;
const TRAILER: usize = 5;

struct Handle {
    offset: usize,
    size: usize,
}

fn handle(reader: &mut Reader) -> Result<Handle, Error> {
    let offset = usize::try_from(reader.varint()?).map_err(|_| Error::corrupt("block offset does not fit"))?;
    let size = usize::try_from(reader.varint()?).map_err(|_| Error::corrupt("block size does not fit"))?;
    Ok(Handle { offset, size })
}

fn block(file: &[u8], at: &Handle) -> Result<Vec<u8>, Error> {
    let end = at.offset.checked_add(at.size).and_then(|end| end.checked_add(TRAILER)).filter(|&end| end <= file.len()).ok_or_else(|| Error::corrupt("block lies outside the table"))?;
    let body = &file[at.offset..at.offset + at.size];
    let kind = file[at.offset + at.size];
    let stored = le32(&file[end - 4..]);
    if unmask_crc(stored) != crc32c::crc32c(&file[at.offset..end - 4]) {
        return Err(Error::corrupt("block checksum does not match"));
    }
    match kind {
        0 => Ok(body.to_vec()),
        1 => snap::raw::Decoder::new().decompress_vec(body).map_err(|_| Error::corrupt("snappy block does not decompress")),
        other => Err(Error::unsupported(format!("block compression {other}"))),
    }
}

type Pair = (Vec<u8>, Vec<u8>);

fn entries(block: &[u8]) -> Result<Vec<Pair>, Error> {
    if block.len() < 4 {
        return Err(Error::corrupt("block is too short"));
    }
    let restarts = le32(&block[block.len() - 4..]) as usize;
    let tail = restarts.checked_mul(4).and_then(|size| size.checked_add(4)).filter(|&tail| tail <= block.len()).ok_or_else(|| Error::corrupt("restart count is wrong"))?;
    let mut reader = Reader::new(&block[..block.len() - tail]);
    let mut key: Vec<u8> = Vec::new();
    let mut out = Vec::new();
    while !reader.is_empty() {
        let shared = reader.varint()? as usize;
        let added = reader.varint()? as usize;
        let value_len = reader.varint()? as usize;
        if shared > key.len() {
            return Err(Error::corrupt("shared prefix is longer than the last key"));
        }
        key.truncate(shared);
        key.extend_from_slice(reader.take(added)?);
        out.push((key.clone(), reader.take(value_len)?.to_vec()));
    }
    Ok(out)
}

pub struct Entry {
    pub key: Vec<u8>,
    pub sequence: u64,
    pub value: Option<Vec<u8>>,
}

pub fn read(file: &[u8]) -> Result<Vec<Entry>, Error> {
    if file.len() < FOOTER || le64(&file[file.len() - 8..]) != MAGIC {
        return Err(Error::corrupt("file is not a table"));
    }
    let mut footer = Reader::new(&file[file.len() - FOOTER..file.len() - 8]);
    handle(&mut footer)?;
    let index = handle(&mut footer)?;
    let mut out = Vec::new();
    for (_, location) in entries(&block(file, &index)?)? {
        let data = handle(&mut Reader::new(&location))?;
        for (mut key, value) in entries(&block(file, &data)?)? {
            let split = key.len().checked_sub(8).ok_or_else(|| Error::corrupt("internal key is too short"))?;
            let tag = le64(&key[split..]);
            key.truncate(split);
            let live = tag & 0xff == 1;
            out.push(Entry { key, sequence: tag >> 8, value: live.then_some(value) });
        }
    }
    Ok(out)
}

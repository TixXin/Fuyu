use std::io::{self, Read, Write};

use flate2::{Crc, read::DeflateDecoder};

use super::{FILES_LIMIT, Refused};

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const END_64: u32 = 0x0706_4b50;
const AFTER: u32 = 0x0807_4b50;
const END_SIZE: usize = 22;
const COMMENT_MOST: usize = 0xffff;
const PIECE: usize = 64 << 10;
const LOCKED: u16 = 1 | 1 << 6 | 1 << 13;
const UTF8: u16 = 1 << 11;
const SIZES_AFTER: u16 = 1 << 3;
const UNIX: u8 = 3;

pub struct Entry {
    pub name: String,
    pub size: u32,
    pub folder: bool,
    method: u16,
    crc: u32,
    data: std::ops::Range<usize>,
    whole: std::ops::Range<usize>,
}

pub struct Archive<'a> {
    bytes: &'a [u8],
    pub entries: Vec<Entry>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], Refused> {
        let end = self
            .at
            .checked_add(length)
            .ok_or(Refused::Damaged("a length is impossible"))?;
        let taken = self
            .bytes
            .get(self.at..end)
            .ok_or(Refused::Damaged("it ends too early"))?;
        self.at = end;
        Ok(taken)
    }

    fn u16(&mut self) -> Result<u16, Refused> {
        self.take(2).map(|two| u16::from_le_bytes([two[0], two[1]]))
    }

    fn u32(&mut self) -> Result<u32, Refused> {
        self.take(4)
            .map(|four| u32::from_le_bytes([four[0], four[1], four[2], four[3]]))
    }
}

fn end_of(bytes: &[u8]) -> Result<usize, Refused> {
    let last = bytes
        .len()
        .checked_sub(END_SIZE)
        .ok_or(Refused::Damaged("it is not a zip file"))?;
    let first = last.saturating_sub(COMMENT_MOST);
    let is_end = |at: &usize| {
        let comment = usize::from(u16::from_le_bytes([bytes[at + 20], bytes[at + 21]]));
        bytes[*at..].starts_with(&END.to_le_bytes()) && at + END_SIZE + comment == bytes.len()
    };
    (first..=last)
        .rev()
        .find(is_end)
        .ok_or(Refused::Damaged("it is not a zip file, or it was cut off"))
}

impl<'a> Archive<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Self, Refused> {
        let end = end_of(bytes)?;
        let mut tail = Reader { bytes, at: end + 4 };
        let (disk, first_disk) = (tail.u16()?, tail.u16()?);
        let (here, all) = (tail.u16()?, tail.u16()?);
        let (size, start) = (tail.u32()?, tail.u32()?);
        let zip64 = end >= 20 && bytes[end - 20..].starts_with(&END_64.to_le_bytes());
        if zip64 || all == u16::MAX || size == u32::MAX || start == u32::MAX {
            return Err(Refused::Unsupported("zip64"));
        }
        if disk != 0 || first_disk != 0 || here != all {
            return Err(Refused::Unsupported("more than one volume"));
        }
        if usize::from(all) > FILES_LIMIT {
            return Err(Refused::TooLarge("the number of files"));
        }
        let start = start as usize;
        if start.checked_add(size as usize) != Some(end) {
            return Err(Refused::Damaged(
                "its table of contents is not where it says",
            ));
        }
        let mut table = Reader {
            bytes: &bytes[..end],
            at: start,
        };
        let entries = (0..all)
            .map(|_| entry(&mut table, bytes, start))
            .collect::<Result<Vec<_>, _>>()?;
        if table.at != end {
            return Err(Refused::Damaged(
                "its table of contents is longer than it says",
            ));
        }
        let mut places: Vec<_> = entries.iter().map(|entry| entry.whole.clone()).collect();
        places.sort_by_key(|place| place.start);
        let mut reached = 0;
        for place in places {
            if place.start < reached {
                return Err(Refused::Damaged("two files share the same bytes"));
            }
            if place.start > reached {
                return Err(Refused::Damaged("some of it belongs to no file"));
            }
            reached = place.end;
        }
        if reached != start {
            return Err(Refused::Damaged("some of it belongs to no file"));
        }
        Ok(Self { bytes, entries })
    }

    pub fn pour<E: From<Refused> + From<io::Error>>(
        &self,
        entry: &Entry,
        into: &mut impl Write,
    ) -> Result<(), E> {
        let packed = &self.bytes[entry.data.clone()];
        let size = u64::from(entry.size);
        let unpacked: Box<dyn Read + '_> = if entry.method == 0 {
            Box::new(packed)
        } else {
            Box::new(DeflateDecoder::new(packed))
        };
        let mut unpacked = unpacked.take(size + 1);
        let (mut crc, mut length) = (Crc::new(), 0);
        let mut piece = vec![0; PIECE];
        loop {
            let read = unpacked
                .read(&mut piece)
                .map_err(|_| Refused::Damaged("a file cannot be unpacked"))?;
            if read == 0 {
                break;
            }
            crc.update(&piece[..read]);
            length += read as u64;
            into.write_all(&piece[..read])?;
        }
        if length != size || crc.sum() != entry.crc {
            return Err(Refused::Damaged("a file is not what the package says it is").into());
        }
        Ok(())
    }
}

fn entry(table: &mut Reader, bytes: &[u8], contents_end: usize) -> Result<Entry, Refused> {
    if table.u32()? != CENTRAL {
        return Err(Refused::Damaged("its table of contents cannot be read"));
    }
    let made_by = table.take(2)?[1];
    table.take(2)?;
    let (flags, method) = (table.u16()?, table.u16()?);
    table.take(4)?;
    let (crc, packed, size) = (table.u32()?, table.u32()?, table.u32()?);
    let (name, extra, comment) = (table.u16()?, table.u16()?, table.u16()?);
    let disk = table.u16()?;
    table.take(2)?;
    let (attributes, offset) = (table.u32()?, table.u32()?);
    let raw = table.take(name.into())?;
    table.take(usize::from(extra) + usize::from(comment))?;
    if [packed, size, offset].contains(&u32::MAX) {
        return Err(Refused::Unsupported("zip64"));
    }
    if disk != 0 {
        return Err(Refused::Unsupported("more than one volume"));
    }
    if flags & LOCKED != 0 {
        return Err(Refused::Unsupported("encryption"));
    }
    if method != 0 && method != 8 {
        return Err(Refused::Unsupported("a compression other than deflate"));
    }
    if flags & UTF8 == 0 && !raw.is_ascii() {
        return Err(Refused::Unsupported("a file name that is not UTF-8"));
    }
    let name = std::str::from_utf8(raw)
        .map_err(|_| Refused::Damaged("a file name is not UTF-8"))?
        .to_owned();
    let folder = name.ends_with('/');
    let kind = attributes >> 16 & 0o170_000;
    if made_by == UNIX && kind != 0 && kind != if folder { 0o040_000 } else { 0o100_000 } {
        return Err(Refused::Name {
            name,
            why: "it is a link or a special file",
        });
    }
    if folder && size != 0 {
        return Err(Refused::Damaged("a folder has content"));
    }
    if method == 0 && packed != size {
        return Err(Refused::Damaged("a file has two different sizes"));
    }

    let truth = [crc, packed, size];
    let mut local = Reader {
        bytes: &bytes[..contents_end],
        at: offset as usize,
    };
    if local.u32()? != LOCAL {
        return Err(Refused::Damaged("a file is not where it should be"));
    }
    local.take(2)?;
    let (local_flags, local_method) = (local.u16()?, local.u16()?);
    local.take(4)?;
    let told = [local.u32()?, local.u32()?, local.u32()?];
    let (local_name, local_extra) = (local.u16()?, local.u16()?);
    let same = local.take(local_name.into())? == raw
        && local_method == method
        && (local_flags ^ flags) & (LOCKED | UTF8 | SIZES_AFTER) == 0
        && (told == truth || flags & SIZES_AFTER != 0 && told == [0; 3]);
    if !same {
        return Err(Refused::Damaged(
            "a file is described in two different ways",
        ));
    }
    local.take(local_extra.into())?;
    let start = local.at;
    local.take(packed as usize)?;
    let end = local.at;
    if flags & SIZES_AFTER != 0 {
        let first = local.u32()?;
        let crc = if first == AFTER { local.u32()? } else { first };
        if [crc, local.u32()?, local.u32()?] != truth {
            return Err(Refused::Damaged(
                "a file is described in two different ways",
            ));
        }
    }
    Ok(Entry {
        name,
        size,
        folder,
        method,
        crc,
        data: start..end,
        whole: offset as usize..local.at,
    })
}

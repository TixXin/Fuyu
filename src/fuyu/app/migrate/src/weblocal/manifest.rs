use std::collections::BTreeSet;

use crate::weblocal::bytes::Reader;
use crate::weblocal::{log, Error};

#[derive(Default)]
pub struct Version {
    pub log_number: u64,
    pub prev_log_number: u64,
    pub tables: BTreeSet<u64>,
}

pub fn read(data: &[u8]) -> Result<Version, Error> {
    let mut version = Version::default();
    let read = log::records(data)?;
    if read.torn_tail || read.records.is_empty() {
        return Err(Error::corrupt("manifest is empty or ends mid-record"));
    }
    let mut numbered = false;
    for record in read.records {
        let mut reader = Reader::new(&record);
        while !reader.is_empty() {
            match reader.varint()? {
                1 => {
                    reader.len_prefixed()?;
                }
                2 => {
                    version.log_number = reader.varint()?;
                    numbered = true;
                }
                3 | 4 => {
                    reader.varint()?;
                }
                5 => {
                    reader.varint()?;
                    reader.len_prefixed()?;
                }
                6 => {
                    reader.varint()?;
                    version.tables.remove(&reader.varint()?);
                }
                7 => {
                    reader.varint()?;
                    let number = reader.varint()?;
                    reader.varint()?;
                    reader.len_prefixed()?;
                    reader.len_prefixed()?;
                    version.tables.insert(number);
                }
                9 => version.prev_log_number = reader.varint()?,
                other => return Err(Error::unsupported(format!("manifest tag {other}"))),
            }
        }
    }
    if !numbered {
        return Err(Error::corrupt("manifest names no log"));
    }
    Ok(version)
}

use crate::weblocal::Error;

pub const MOST_UNPACKED: usize = 64 * 1024 * 1024;

pub fn unpack_snappy(packed: &[u8]) -> Result<Vec<u8>, Error> {
    let broken = || Error::corrupt("snappy block does not decompress");
    if snap::raw::decompress_len(packed).map_err(|_| broken())? > MOST_UNPACKED {
        return Err(Error::corrupt("snappy block is too big"));
    }
    snap::raw::Decoder::new().decompress_vec(packed).map_err(|_| broken())
}

pub struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.at >= self.data.len()
    }

    pub fn take(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let end = self.at.checked_add(len).filter(|&end| end <= self.data.len()).ok_or_else(|| Error::corrupt("record runs past its end"))?;
        let out = &self.data[self.at..end];
        self.at = end;
        Ok(out)
    }

    pub fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }

    pub fn varint(&mut self) -> Result<u64, Error> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.u8()?;
            if shift == 63 && byte > 1 {
                break;
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(Error::corrupt("varint is too long"))
    }

    pub fn len_prefixed(&mut self) -> Result<&'a [u8], Error> {
        let len = usize::try_from(self.varint()?).map_err(|_| Error::corrupt("length does not fit"))?;
        self.take(len)
    }
}

pub fn le32(data: &[u8]) -> u32 {
    let mut raw = [0u8; 4];
    raw.copy_from_slice(&data[..4]);
    u32::from_le_bytes(raw)
}

pub fn le64(data: &[u8]) -> u64 {
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&data[..8]);
    u64::from_le_bytes(raw)
}

pub fn unmask_crc(stored: u32) -> u32 {
    stored.wrapping_sub(0xa282_ead8).rotate_left(15)
}

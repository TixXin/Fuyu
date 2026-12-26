const END: u16 = 256;
const LENGTH_BASE: [u16; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const FAR_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385,
    24577,
];
const FAR_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
const LONGEST: usize = 15;

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
    held: u32,
    count: u32,
}

impl Bits<'_> {
    fn take(&mut self, wanted: u32) -> Option<u32> {
        while self.count < wanted {
            self.held |= u32::from(*self.bytes.get(self.at)?) << self.count;
            self.at += 1;
            self.count += 8;
        }
        let value = self.held & ((1 << wanted) - 1);
        self.held >>= wanted;
        self.count -= wanted;
        Some(value)
    }

    fn whole(&mut self, wanted: usize) -> Option<&[u8]> {
        (self.held, self.count) = (0, 0);
        let taken = self.bytes.get(self.at..self.at.checked_add(wanted)?)?;
        self.at += wanted;
        Some(taken)
    }
}

struct Codes {
    counts: [u16; LONGEST + 1],
    symbols: Vec<u16>,
}

impl Codes {
    fn new(lengths: &[u8]) -> Option<Self> {
        let mut counts = [0u16; LONGEST + 1];
        for length in lengths {
            counts[usize::from(*length)] += 1;
        }
        counts[0] = 0;
        let mut left = 1i32;
        for count in &counts[1..] {
            left = left * 2 - i32::from(*count);
            if left < 0 {
                return None;
            }
        }
        let mut symbols: Vec<u16> = Vec::with_capacity(lengths.len());
        for length in 1..counts.len() {
            symbols.extend((0..lengths.len() as u16).filter(|symbol| usize::from(lengths[usize::from(*symbol)]) == length));
        }
        Some(Self { counts, symbols })
    }

    fn read(&self, bits: &mut Bits<'_>) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for count in &self.counts[1..] {
            code |= bits.take(1)? as i32;
            let count = i32::from(*count);
            if code - count < first {
                return self.symbols.get((index + code - first) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

fn fixed() -> Option<(Codes, Codes)> {
    let mut lengths = [8u8; 288];
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    Some((Codes::new(&lengths)?, Codes::new(&[5; 30])?))
}

fn described(bits: &mut Bits<'_>) -> Option<(Codes, Codes)> {
    let literals = bits.take(5)? as usize + 257;
    let fars = bits.take(5)? as usize + 1;
    let given = bits.take(4)? as usize + 4;
    if literals > 286 || fars > 30 {
        return None;
    }
    let mut lengths = [0u8; 19];
    for place in &ORDER[..given] {
        lengths[*place] = bits.take(3)? as u8;
    }
    let codes = Codes::new(&lengths)?;
    let mut lengths = Vec::with_capacity(literals + fars);
    while lengths.len() < literals + fars {
        let (value, times) = match codes.read(bits)? {
            symbol @ 0..=15 => (symbol as u8, 1),
            16 => (*lengths.last()?, 3 + bits.take(2)?),
            17 => (0, 3 + bits.take(3)?),
            _ => (0, 11 + bits.take(7)?),
        };
        lengths.extend(std::iter::repeat_n(value, times as usize));
    }
    if lengths.len() > literals + fars || lengths[usize::from(END)] == 0 {
        return None;
    }
    Some((Codes::new(&lengths[..literals])?, Codes::new(&lengths[literals..])?))
}

fn coded(bits: &mut Bits<'_>, literals: &Codes, fars: &Codes, out: &mut Vec<u8>, limit: usize) -> Option<()> {
    loop {
        let symbol = literals.read(bits)?;
        if symbol == END {
            return Some(());
        }
        if symbol < END {
            if out.len() >= limit {
                return None;
            }
            out.push(symbol as u8);
            continue;
        }
        let at = usize::from(symbol - END - 1);
        let length = usize::from(*LENGTH_BASE.get(at)?) + bits.take(u32::from(LENGTH_EXTRA[at]))? as usize;
        let at = usize::from(fars.read(bits)?);
        let far = usize::from(*FAR_BASE.get(at)?) + bits.take(u32::from(FAR_EXTRA[at]))? as usize;
        let start = out.len().checked_sub(far)?;
        if out.len() + length > limit {
            return None;
        }
        for from in start..start + length {
            out.push(out[from]);
        }
    }
}

pub fn adler(bytes: &[u8]) -> u32 {
    let (mut low, mut high) = (1u32, 0u32);
    for part in bytes.chunks(5_552) {
        for byte in part {
            low += u32::from(*byte);
            high += low;
        }
        low %= 65_521;
        high %= 65_521;
    }
    high << 16 | low
}

pub fn unzip(packed: &[u8], limit: usize) -> Option<Vec<u8>> {
    let [method, flags, rest @ ..] = packed else { return None };
    let head = u16::from_be_bytes([*method, *flags]);
    if method & 0x0f != 8 || !head.is_multiple_of(31) || flags & 0x20 != 0 {
        return None;
    }
    let mut bits = Bits { bytes: rest, at: 0, held: 0, count: 0 };
    let mut out = Vec::new();
    loop {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => {
                let [a, b, c, d] = *bits.whole(4)? else { return None };
                let length = u16::from_le_bytes([a, b]);
                if length != !u16::from_le_bytes([c, d]) || out.len() + usize::from(length) > limit {
                    return None;
                }
                out.extend_from_slice(bits.whole(usize::from(length))?);
            }
            1 => {
                let (literals, fars) = fixed()?;
                coded(&mut bits, &literals, &fars, &mut out, limit)?;
            }
            2 => {
                let (literals, fars) = described(&mut bits)?;
                coded(&mut bits, &literals, &fars, &mut out, limit)?;
            }
            _ => return None,
        }
        if last {
            break;
        }
    }
    let sum: [u8; 4] = bits.whole(4)?.try_into().ok()?;
    (u32::from_be_bytes(sum) == adler(&out)).then_some(out)
}

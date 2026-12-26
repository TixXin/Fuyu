const ECC_PER_BLOCK: [usize; 41] = [
    0, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    28, 28, 28, 28, 28, 28,
];
const BLOCKS: [usize; 41] = [
    1, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43,
    45, 47, 49,
];
const QUIET: usize = 4;
const SCALE: usize = 4;
const BMP_HEAD: usize = 62;

fn raw_modules(version: usize) -> usize {
    let mut modules = (16 * version + 128) * version + 64;
    if version >= 2 {
        let align = version / 7 + 2;
        modules -= (25 * align - 10) * align - 55;
        if version >= 7 {
            modules -= 36;
        }
    }
    modules
}

fn data_words(version: usize) -> usize {
    raw_modules(version) / 8 - ECC_PER_BLOCK[version] * BLOCKS[version]
}

fn multiply(x: u8, y: u8) -> u8 {
    let mut z = 0u16;
    for at in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11d);
        z ^= u16::from((y >> at) & 1) * u16::from(x);
    }
    z as u8
}

fn divisor(degree: usize) -> Vec<u8> {
    let mut found = vec![0; degree];
    found[degree - 1] = 1;
    let mut root = 1;
    for _ in 0..degree {
        for at in 0..degree {
            found[at] = multiply(found[at], root);
            if at + 1 < degree {
                found[at] ^= found[at + 1];
            }
        }
        root = multiply(root, 2);
    }
    found
}

fn remainder(data: &[u8], divisor: &[u8]) -> Vec<u8> {
    let mut found = vec![0; divisor.len()];
    for byte in data {
        let factor = byte ^ found.remove(0);
        found.push(0);
        for (word, part) in found.iter_mut().zip(divisor) {
            *word ^= multiply(*part, factor);
        }
    }
    found
}

fn encode(bytes: &[u8], version: usize) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    let mut push = |value: usize, length: usize| bits.extend((0..length).rev().map(|at| (value >> at) & 1 == 1));
    push(0b0100, 4);
    push(bytes.len(), if version <= 9 { 8 } else { 16 });
    for byte in bytes {
        push(usize::from(*byte), 8);
    }
    let words = data_words(version);
    let end = (words * 8).min(bits.len() + 4);
    bits.resize(end.next_multiple_of(8), false);
    let mut found: Vec<u8> = bits.chunks(8).map(|bits| bits.iter().fold(0, |word, bit| (word << 1) | u8::from(*bit))).collect();
    let mut pad = 0xec;
    while found.len() < words {
        found.push(pad);
        pad ^= 0xec ^ 0x11;
    }
    found
}

fn interleave(data: &[u8], version: usize) -> Vec<u8> {
    let (count, ecc) = (BLOCKS[version], ECC_PER_BLOCK[version]);
    let raw = raw_modules(version) / 8;
    let short_blocks = count - raw % count;
    let short = raw / count - ecc;
    let divisor = divisor(ecc);
    let mut rest = data;
    let mut blocks: Vec<(&[u8], Vec<u8>)> = Vec::new();
    for at in 0..count {
        let (block, left) = rest.split_at(short + usize::from(at >= short_blocks));
        rest = left;
        blocks.push((block, remainder(block, &divisor)));
    }
    let words = (0..=short).flat_map(|at| blocks.iter().filter_map(move |(block, _)| block.get(at).copied()));
    let checks = (0..ecc).flat_map(|at| blocks.iter().map(move |(_, check)| check[at]));
    words.chain(checks).collect()
}

fn alignments(version: usize, size: usize) -> Vec<usize> {
    if version == 1 {
        return Vec::new();
    }
    let count = version / 7 + 2;
    let step = if version == 32 { 26 } else { (version * 4 + 4).div_ceil(count * 2 - 2) * 2 };
    let mut found: Vec<usize> = (0..count - 1).rev().map(|at| size - 7 - at * step).collect();
    found.insert(0, 6);
    found
}

struct Grid {
    size: usize,
    dark: Vec<bool>,
    fixed: Vec<bool>,
}

impl Grid {
    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y * self.size + x] = dark;
        self.fixed[y * self.size + x] = true;
    }

    fn square(&mut self, x: usize, y: usize, reach: isize, dark: impl Fn(isize) -> bool) {
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let at = x.checked_add_signed(dx).zip(y.checked_add_signed(dy)).filter(|(x, y)| *x < self.size && *y < self.size);
                if let Some((x, y)) = at {
                    self.set(x, y, dark(dx.abs().max(dy.abs())));
                }
            }
        }
    }

    fn draw_fixed(&mut self, version: usize) {
        let size = self.size;
        for at in 0..size {
            self.set(6, at, at % 2 == 0);
            self.set(at, 6, at % 2 == 0);
        }
        for (x, y) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            self.square(x, y, 4, |far| far != 2 && far != 4);
        }
        let align = alignments(version, size);
        let last = align.len().saturating_sub(1);
        for (i, x) in align.iter().enumerate() {
            for (j, y) in align.iter().enumerate() {
                if ![(0, 0), (0, last), (last, 0)].contains(&(i, j)) {
                    self.square(*x, *y, 2, |far| far != 1);
                }
            }
        }
        self.draw_format(0);
        if version >= 7 {
            let mut rest = version;
            for _ in 0..12 {
                rest = (rest << 1) ^ ((rest >> 11) * 0x1f25);
            }
            let bits = (version << 12) | rest;
            for at in 0..18 {
                let dark = (bits >> at) & 1 == 1;
                let (a, b) = (size - 11 + at % 3, at / 3);
                self.set(a, b, dark);
                self.set(b, a, dark);
            }
        }
    }

    fn draw_format(&mut self, mask: usize) {
        let size = self.size;
        let mut rest = mask;
        for _ in 0..10 {
            rest = (rest << 1) ^ ((rest >> 9) * 0x537);
        }
        let bits = ((mask << 10) | rest) ^ 0x5412;
        let dark = |at: usize| (bits >> at) & 1 == 1;
        for at in 0..=5 {
            self.set(8, at, dark(at));
        }
        self.set(8, 7, dark(6));
        self.set(8, 8, dark(7));
        self.set(7, 8, dark(8));
        for at in 9..15 {
            self.set(14 - at, 8, dark(at));
        }
        for at in 0..8 {
            self.set(size - 1 - at, 8, dark(at));
        }
        for at in 8..15 {
            self.set(8, size - 15 + at, dark(at));
        }
        self.set(8, size - 8, true);
    }

    fn draw_words(&mut self, data: &[u8]) {
        let size = self.size;
        let mut bits = data.iter().flat_map(|word| (0..8).rev().map(move |at| (word >> at) & 1 == 1));
        for right in (1..size).rev().step_by(2).map(|right| if right <= 6 { right - 1 } else { right }) {
            for down in 0..size {
                let y = if (right + 1) & 2 == 0 { size - 1 - down } else { down };
                for x in [right, right - 1] {
                    if !self.fixed[y * size + x] {
                        self.dark[y * size + x] = bits.next().unwrap_or(false);
                    }
                }
            }
        }
    }

    fn turn(&mut self, mask: usize) {
        for y in 0..self.size {
            for x in 0..self.size {
                let at = y * self.size + x;
                self.dark[at] ^= !self.fixed[at] && masked(mask, x, y);
            }
        }
    }

    fn penalty(&self) -> usize {
        let size = self.size;
        let dark = |x: usize, y: usize| self.dark[y * size + x];
        let mut score = 0;
        for at in 0..size {
            let across: Vec<bool> = (0..size).map(|x| dark(x, at)).collect();
            let down: Vec<bool> = (0..size).map(|y| dark(at, y)).collect();
            score += line_score(&across) + line_score(&down);
        }
        for y in 0..size - 1 {
            for x in 0..size - 1 {
                let one = dark(x, y);
                if one == dark(x + 1, y) && one == dark(x, y + 1) && one == dark(x + 1, y + 1) {
                    score += 3;
                }
            }
        }
        let total = size * size;
        let count = self.dark.iter().filter(|dark| **dark).count();
        let off = (count * 20).abs_diff(total * 10).div_ceil(total);
        (score + off * 10).saturating_sub(10)
    }
}

fn masked(mask: usize, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y).is_multiple_of(2),
        1 => y.is_multiple_of(2),
        2 => x.is_multiple_of(3),
        3 => (x + y).is_multiple_of(3),
        4 => (x / 3 + y / 2).is_multiple_of(2),
        5 => (x * y) % 2 + (x * y) % 3 == 0,
        6 => ((x * y) % 2 + (x * y) % 3).is_multiple_of(2),
        _ => ((x + y) % 2 + (x * y) % 3).is_multiple_of(2),
    }
}

fn line_score(line: &[bool]) -> usize {
    const FINDER: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
    let runs = line.chunk_by(|one, next| one == next).map(<[bool]>::len);
    let long: usize = runs.filter(|run| *run >= 5).map(|run| run - 2).sum();
    let finders = line.windows(11).map(|part| usize::from(part == FINDER) + usize::from(part.iter().rev().eq(FINDER.iter()))).sum::<usize>();
    long + finders * 40
}

pub struct Matrix {
    pub size: usize,
    dark: Vec<bool>,
}

impl Matrix {
    pub fn dark(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }
}

pub fn matrix(text: &str) -> Option<Matrix> {
    let bytes = text.as_bytes();
    let fits = |version: &usize| 4 + if *version <= 9 { 8 } else { 16 } + bytes.len() * 8 <= data_words(*version) * 8;
    let version = (1..=40).find(fits)?;
    let size = version * 4 + 17;
    let mut grid = Grid { size, dark: vec![false; size * size], fixed: vec![false; size * size] };
    grid.draw_fixed(version);
    grid.draw_words(&interleave(&encode(bytes, version), version));
    let mut best = (usize::MAX, 0);
    for mask in 0..8 {
        grid.turn(mask);
        grid.draw_format(mask);
        best = best.min((grid.penalty(), mask));
        grid.turn(mask);
    }
    grid.turn(best.1);
    grid.draw_format(best.1);
    Some(Matrix { size, dark: grid.dark })
}

pub fn picture(text: &str) -> Option<Vec<u8>> {
    let matrix = matrix(text)?;
    let side = (matrix.size + QUIET * 2) * SCALE;
    let stride = side.div_ceil(32) * 4;
    let mut bytes = Vec::with_capacity(BMP_HEAD + stride * side);
    bytes.extend(b"BM");
    for word in [BMP_HEAD + stride * side, 0, BMP_HEAD, 40, side, side, 1 | (1 << 16), 0, stride * side, 2835, 2835, 2, 2] {
        bytes.extend((word as u32).to_le_bytes());
    }
    bytes.extend([0xff, 0xff, 0xff, 0, 0, 0, 0, 0]);
    for row in (0..side).rev() {
        let mut line = vec![0u8; stride];
        for column in 0..side {
            let at = |place: usize| (place / SCALE).checked_sub(QUIET).filter(|at| *at < matrix.size);
            if at(column).zip(at(row)).is_some_and(|(x, y)| matrix.dark(x, y)) {
                line[column / 8] |= 0x80 >> (column % 8);
            }
        }
        bytes.extend(line);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_a_one_bit_bitmap_with_a_quiet_edge() {
        let bytes = picture("fuyu").expect("a short text fits");
        let side = (21 + 8) * 4;
        assert_eq!(&bytes[..2], b"BM");
        assert_eq!(u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize, bytes.len());
        assert_eq!(bytes[18], side as u8);
        assert_eq!(bytes.len(), 62 + 16 * side);
        assert!(bytes[62..62 + 16 * 16].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn a_text_that_is_too_long_has_no_picture() {
        assert!(picture(&"x".repeat(2331)).is_some());
        assert!(picture(&"x".repeat(2332)).is_none());
    }
}

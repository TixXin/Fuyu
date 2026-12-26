use crate::crypto::CryptoError;

const KEY_LEN: usize = 32;

const BLAKE2B_IV: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];

const BLAKE2B_SIGMA: [[usize; 16]; 12] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
];

struct Blake2b {
    h: [u64; 8],
    t: u128,
    buf: [u8; 128],
    buf_len: usize,
    out_len: usize,
}

impl Blake2b {
    fn new(out_len: usize) -> Self {
        let mut h = BLAKE2B_IV;
        h[0] ^= 0x0101_0000 ^ (out_len as u64);
        Self {
            h,
            t: 0,
            buf: [0u8; 128],
            buf_len: 0,
            out_len,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            if self.buf_len == 128 {
                self.t += 128;
                let block = self.buf;
                self.compress(&block, false);
                self.buf_len = 0;
            }
            let take = (128 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
        }
    }

    fn finalize_into(mut self, out: &mut [u8]) {
        self.t += self.buf_len as u128;
        for b in &mut self.buf[self.buf_len..] {
            *b = 0;
        }
        let block = self.buf;
        self.compress(&block, true);
        let mut full = [0u8; 64];
        for (i, &word) in self.h.iter().enumerate() {
            full[i * 8..i * 8 + 8].copy_from_slice(&word.to_le_bytes());
        }
        let len = out.len().min(self.out_len);
        out[..len].copy_from_slice(&full[..len]);
    }

    fn compress(&mut self, block: &[u8; 128], last: bool) {
        let mut v = [0u64; 16];
        v[0..8].copy_from_slice(&self.h);
        v[8..16].copy_from_slice(&BLAKE2B_IV);
        v[12] ^= self.t as u64;
        v[13] ^= (self.t >> 64) as u64;
        if last {
            v[14] = !v[14];
        }
        let mut m = [0u64; 16];
        for (i, slot) in m.iter_mut().enumerate() {
            let off = i * 8;
            *slot = u64::from_le_bytes([
                block[off],
                block[off + 1],
                block[off + 2],
                block[off + 3],
                block[off + 4],
                block[off + 5],
                block[off + 6],
                block[off + 7],
            ]);
        }
        for sigma in &BLAKE2B_SIGMA {
            blake2b_g(&mut v, 0, 4, 8, 12, m[sigma[0]], m[sigma[1]]);
            blake2b_g(&mut v, 1, 5, 9, 13, m[sigma[2]], m[sigma[3]]);
            blake2b_g(&mut v, 2, 6, 10, 14, m[sigma[4]], m[sigma[5]]);
            blake2b_g(&mut v, 3, 7, 11, 15, m[sigma[6]], m[sigma[7]]);
            blake2b_g(&mut v, 0, 5, 10, 15, m[sigma[8]], m[sigma[9]]);
            blake2b_g(&mut v, 1, 6, 11, 12, m[sigma[10]], m[sigma[11]]);
            blake2b_g(&mut v, 2, 7, 8, 13, m[sigma[12]], m[sigma[13]]);
            blake2b_g(&mut v, 3, 4, 9, 14, m[sigma[14]], m[sigma[15]]);
        }
        for i in 0..8 {
            self.h[i] ^= v[i] ^ v[i + 8];
        }
    }
}

fn blake2b_g(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

fn blake2b_long(parts: &[&[u8]], out: &mut [u8]) {
    let out_len = out.len();
    let len_le = (out_len as u32).to_le_bytes();
    if out_len <= 64 {
        let mut h = Blake2b::new(out_len);
        h.update(&len_le);
        for part in parts {
            h.update(part);
        }
        h.finalize_into(out);
        return;
    }
    let r = out_len.div_ceil(32) - 2;
    let mut prev = [0u8; 64];
    let mut h = Blake2b::new(64);
    h.update(&len_le);
    for part in parts {
        h.update(part);
    }
    h.finalize_into(&mut prev);
    out[0..32].copy_from_slice(&prev[0..32]);
    for i in 1..r {
        let mut next = [0u8; 64];
        let mut step = Blake2b::new(64);
        step.update(&prev);
        step.finalize_into(&mut next);
        out[i * 32..i * 32 + 32].copy_from_slice(&next[0..32]);
        prev = next;
    }
    let rem = out_len - 32 * r;
    let mut last = Blake2b::new(rem);
    last.update(&prev);
    last.finalize_into(&mut out[32 * r..]);
}

#[derive(Clone, Copy)]
struct ArgonBlock([u64; 128]);

impl Default for ArgonBlock {
    fn default() -> Self {
        Self([0u64; 128])
    }
}

impl ArgonBlock {
    fn from_bytes(bytes: &[u8; 1024]) -> Self {
        let mut words = [0u64; 128];
        for (slot, chunk) in words.iter_mut().zip(bytes.as_chunks::<8>().0) {
            *slot = u64::from_le_bytes([
                chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
            ]);
        }
        Self(words)
    }

    fn to_bytes(self) -> [u8; 1024] {
        let mut out = [0u8; 1024];
        for (chunk, word) in out.as_chunks_mut::<8>().0.iter_mut().zip(self.0) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        out
    }

    fn xor_assign(&mut self, other: &Self) {
        for (a, &b) in self.0.iter_mut().zip(other.0.iter()) {
            *a ^= b;
        }
    }
}

fn f_blamka(x: u64, y: u64) -> u64 {
    let xy = (x & 0xFFFF_FFFF).wrapping_mul(y & 0xFFFF_FFFF);
    x.wrapping_add(y).wrapping_add(xy.wrapping_shl(1))
}

fn blamka_g(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize) {
    v[a] = f_blamka(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = f_blamka(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = f_blamka(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = f_blamka(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

fn permute_p(v: &mut [u64; 16]) {
    blamka_g(v, 0, 4, 8, 12);
    blamka_g(v, 1, 5, 9, 13);
    blamka_g(v, 2, 6, 10, 14);
    blamka_g(v, 3, 7, 11, 15);
    blamka_g(v, 0, 5, 10, 15);
    blamka_g(v, 1, 6, 11, 12);
    blamka_g(v, 2, 7, 8, 13);
    blamka_g(v, 3, 4, 9, 14);
}

fn argon_compress(x: &ArgonBlock, y: &ArgonBlock) -> ArgonBlock {
    let mut r = ArgonBlock::default();
    for i in 0..128 {
        r.0[i] = x.0[i] ^ y.0[i];
    }
    let mut z = r;
    for row in 0..8 {
        let mut slice = [0u64; 16];
        slice.copy_from_slice(&z.0[row * 16..row * 16 + 16]);
        permute_p(&mut slice);
        z.0[row * 16..row * 16 + 16].copy_from_slice(&slice);
    }
    for col in 0..8 {
        let mut slice = [0u64; 16];
        for row in 0..8 {
            slice[row * 2] = z.0[row * 16 + col * 2];
            slice[row * 2 + 1] = z.0[row * 16 + col * 2 + 1];
        }
        permute_p(&mut slice);
        for row in 0..8 {
            z.0[row * 16 + col * 2] = slice[row * 2];
            z.0[row * 16 + col * 2 + 1] = slice[row * 2 + 1];
        }
    }
    z.xor_assign(&r);
    z
}

fn next_addresses(input: &mut ArgonBlock) -> ArgonBlock {
    input.0[6] = input.0[6].wrapping_add(1);
    let zero = ArgonBlock::default();
    let mid = argon_compress(&zero, input);
    argon_compress(&zero, &mid)
}

pub fn argon2id_derive(
    password: &[u8],
    salt: &[u8],
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
) -> Result<[u8; KEY_LEN], CryptoError> {
    let mut out = [0u8; KEY_LEN];
    argon2id_hash(
        password,
        salt,
        &[],
        &[],
        memory_kib,
        iterations,
        parallelism,
        &mut out,
    )?;
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn argon2id_hash(
    password: &[u8],
    salt: &[u8],
    secret: &[u8],
    ad: &[u8],
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
    out: &mut [u8],
) -> Result<(), CryptoError> {
    if parallelism == 0
        || iterations == 0
        || salt.len() < 8
        || out.len() < 4
        || memory_kib < 8 * parallelism
    {
        return Err(CryptoError::InvalidMeta);
    }
    let lanes = parallelism as usize;
    let segment_len = (memory_kib as usize) / (lanes * 4);
    if segment_len == 0 {
        return Err(CryptoError::InvalidMeta);
    }
    let lane_len = segment_len * 4;
    let memory_blocks = lanes * lane_len;

    let mut h0_hasher = Blake2b::new(64);
    h0_hasher.update(&parallelism.to_le_bytes());
    h0_hasher.update(&(out.len() as u32).to_le_bytes());
    h0_hasher.update(&memory_kib.to_le_bytes());
    h0_hasher.update(&iterations.to_le_bytes());
    h0_hasher.update(&0x13u32.to_le_bytes());
    h0_hasher.update(&2u32.to_le_bytes());
    h0_hasher.update(&(password.len() as u32).to_le_bytes());
    h0_hasher.update(password);
    h0_hasher.update(&(salt.len() as u32).to_le_bytes());
    h0_hasher.update(salt);
    h0_hasher.update(&(secret.len() as u32).to_le_bytes());
    h0_hasher.update(secret);
    h0_hasher.update(&(ad.len() as u32).to_le_bytes());
    h0_hasher.update(ad);
    let mut h0 = [0u8; 64];
    h0_hasher.finalize_into(&mut h0);

    let mut blocks = vec![ArgonBlock::default(); memory_blocks];
    let mut raw_block = [0u8; 1024];
    for lane in 0..lanes {
        let lane_le = (lane as u32).to_le_bytes();
        blake2b_long(&[&h0, &0u32.to_le_bytes(), &lane_le], &mut raw_block);
        blocks[lane * lane_len] = ArgonBlock::from_bytes(&raw_block);
        blake2b_long(&[&h0, &1u32.to_le_bytes(), &lane_le], &mut raw_block);
        blocks[lane * lane_len + 1] = ArgonBlock::from_bytes(&raw_block);
    }

    for pass in 0..(iterations as usize) {
        for slice in 0..4usize {
            let data_independent = pass == 0 && slice < 2;
            for lane in 0..lanes {
                let mut addr_input = ArgonBlock::default();
                let mut addresses = ArgonBlock::default();
                if data_independent {
                    addr_input.0[0] = pass as u64;
                    addr_input.0[1] = lane as u64;
                    addr_input.0[2] = slice as u64;
                    addr_input.0[3] = memory_blocks as u64;
                    addr_input.0[4] = u64::from(iterations);
                    addr_input.0[5] = 2;
                    addresses = next_addresses(&mut addr_input);
                }
                let start_idx = if pass == 0 && slice == 0 { 2 } else { 0 };
                for idx in start_idx..segment_len {
                    if data_independent && idx > 0 && idx % 128 == 0 {
                        addresses = next_addresses(&mut addr_input);
                    }
                    let curr_col = slice * segment_len + idx;
                    let prev_col = if curr_col == 0 { lane_len - 1 } else { curr_col - 1 };
                    let pseudo_rand = if data_independent {
                        addresses.0[idx % 128]
                    } else {
                        blocks[lane * lane_len + prev_col].0[0]
                    };
                    let j1 = pseudo_rand & 0xFFFF_FFFF;
                    let j2 = (pseudo_rand >> 32) as usize;
                    let ref_lane = if pass == 0 && slice == 0 {
                        lane
                    } else {
                        j2 % lanes
                    };
                    let same_lane = ref_lane == lane;
                    let ref_area_size = if pass == 0 {
                        if slice == 0 {
                            idx - 1
                        } else if same_lane {
                            slice * segment_len + idx - 1
                        } else if idx == 0 {
                            slice * segment_len - 1
                        } else {
                            slice * segment_len
                        }
                    } else if same_lane {
                        lane_len - segment_len + idx - 1
                    } else if idx == 0 {
                        lane_len - segment_len - 1
                    } else {
                        lane_len - segment_len
                    };
                    let x = (j1 * j1) >> 32;
                    let y = ((ref_area_size as u64) * x) >> 32;
                    let rel_pos = ref_area_size - 1 - (y as usize);
                    let start_pos = if pass == 0 || slice == 3 {
                        0
                    } else {
                        (slice + 1) * segment_len
                    };
                    let ref_col = (start_pos + rel_pos) % lane_len;

                    let compressed = argon_compress(
                        &blocks[lane * lane_len + prev_col],
                        &blocks[ref_lane * lane_len + ref_col],
                    );
                    let target = &mut blocks[lane * lane_len + curr_col];
                    if pass == 0 {
                        *target = compressed;
                    } else {
                        target.xor_assign(&compressed);
                    }
                }
            }
        }
    }

    let mut final_block = blocks[lane_len - 1];
    for lane in 1..lanes {
        final_block.xor_assign(&blocks[lane * lane_len + lane_len - 1]);
    }
    let final_bytes = final_block.to_bytes();
    blake2b_long(&[&final_bytes], out);
    Ok(())
}

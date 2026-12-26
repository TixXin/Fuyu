const TAG_LEN: usize = 16;

fn quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    state[a] = state[a].wrapping_add(state[b]);
    state[d] = (state[d] ^ state[a]).rotate_left(16);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_left(12);
    state[a] = state[a].wrapping_add(state[b]);
    state[d] = (state[d] ^ state[a]).rotate_left(8);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_left(7);
}

fn chacha20_rounds(state: &mut [u32; 16]) {
    for _ in 0..10 {
        quarter_round(state, 0, 4, 8, 12);
        quarter_round(state, 1, 5, 9, 13);
        quarter_round(state, 2, 6, 10, 14);
        quarter_round(state, 3, 7, 11, 15);
        quarter_round(state, 0, 5, 10, 15);
        quarter_round(state, 1, 6, 11, 12);
        quarter_round(state, 2, 7, 8, 13);
        quarter_round(state, 3, 4, 9, 14);
    }
}

fn read_u32_le(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn hchacha20(key: &[u8; 32], nonce16: &[u8; 16]) -> [u8; 32] {
    let mut state = [
        0x6170_7865,
        0x3320_646e,
        0x7962_2d32,
        0x6b20_6574,
        read_u32_le(&key[0..4]),
        read_u32_le(&key[4..8]),
        read_u32_le(&key[8..12]),
        read_u32_le(&key[12..16]),
        read_u32_le(&key[16..20]),
        read_u32_le(&key[20..24]),
        read_u32_le(&key[24..28]),
        read_u32_le(&key[28..32]),
        read_u32_le(&nonce16[0..4]),
        read_u32_le(&nonce16[4..8]),
        read_u32_le(&nonce16[8..12]),
        read_u32_le(&nonce16[12..16]),
    ];
    chacha20_rounds(&mut state);
    let mut out = [0u8; 32];
    for (idx, &word_idx) in [0usize, 1, 2, 3, 12, 13, 14, 15].iter().enumerate() {
        out[idx * 4..idx * 4 + 4].copy_from_slice(&state[word_idx].to_le_bytes());
    }
    out
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce12: &[u8; 12]) -> [u8; 64] {
    let initial = [
        0x6170_7865,
        0x3320_646e,
        0x7962_2d32,
        0x6b20_6574,
        read_u32_le(&key[0..4]),
        read_u32_le(&key[4..8]),
        read_u32_le(&key[8..12]),
        read_u32_le(&key[12..16]),
        read_u32_le(&key[16..20]),
        read_u32_le(&key[20..24]),
        read_u32_le(&key[24..28]),
        read_u32_le(&key[28..32]),
        counter,
        read_u32_le(&nonce12[0..4]),
        read_u32_le(&nonce12[4..8]),
        read_u32_le(&nonce12[8..12]),
    ];
    let mut working = initial;
    chacha20_rounds(&mut working);
    let mut out = [0u8; 64];
    for i in 0..16 {
        let word = working[i].wrapping_add(initial[i]);
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

fn chacha20_xor(key: &[u8; 32], start_counter: u32, nonce12: &[u8; 12], data: &mut [u8]) {
    let mut counter = start_counter;
    for chunk in data.chunks_mut(64) {
        let block = chacha20_block(key, counter, nonce12);
        for (dst, &ks) in chunk.iter_mut().zip(block.iter()) {
            *dst ^= ks;
        }
        counter = counter.wrapping_add(1);
    }
}

struct Poly1305 {
    r: [u64; 5],
    s: [u32; 4],
    h: [u64; 5],
}

impl Poly1305 {
    fn new(key: &[u8; 32]) -> Self {
        let t0 = u64::from(read_u32_le(&key[0..4]));
        let t1 = u64::from(read_u32_le(&key[4..8]));
        let t2 = u64::from(read_u32_le(&key[8..12]));
        let t3 = u64::from(read_u32_le(&key[12..16]));
        let r = [
            t0 & 0x03ff_ffff,
            ((t0 >> 26) | (t1 << 6)) & 0x03ff_ff03,
            ((t1 >> 20) | (t2 << 12)) & 0x03ff_c0ff,
            ((t2 >> 14) | (t3 << 18)) & 0x03f0_3fff,
            (t3 >> 8) & 0x000f_ffff,
        ];
        let s = [
            read_u32_le(&key[16..20]),
            read_u32_le(&key[20..24]),
            read_u32_le(&key[24..28]),
            read_u32_le(&key[28..32]),
        ];
        Self { r, s, h: [0; 5] }
    }

    fn blocks(&mut self, mut input: &[u8], hibit: u64) {
        let s1 = self.r[1] * 5;
        let s2 = self.r[2] * 5;
        let s3 = self.r[3] * 5;
        let s4 = self.r[4] * 5;
        while input.len() >= 16 {
            let t0 = u64::from(read_u32_le(&input[0..4]));
            let t1 = u64::from(read_u32_le(&input[4..8]));
            let t2 = u64::from(read_u32_le(&input[8..12]));
            let t3 = u64::from(read_u32_le(&input[12..16]));

            self.h[0] += t0 & 0x03ff_ffff;
            self.h[1] += ((t0 >> 26) | (t1 << 6)) & 0x03ff_ffff;
            self.h[2] += ((t1 >> 20) | (t2 << 12)) & 0x03ff_ffff;
            self.h[3] += ((t2 >> 14) | (t3 << 18)) & 0x03ff_ffff;
            self.h[4] += (t3 >> 8) | (hibit << 24);

            let d0 = u128::from(self.h[0]) * u128::from(self.r[0])
                + u128::from(self.h[1]) * u128::from(s4)
                + u128::from(self.h[2]) * u128::from(s3)
                + u128::from(self.h[3]) * u128::from(s2)
                + u128::from(self.h[4]) * u128::from(s1);
            let mut d1 = u128::from(self.h[0]) * u128::from(self.r[1])
                + u128::from(self.h[1]) * u128::from(self.r[0])
                + u128::from(self.h[2]) * u128::from(s4)
                + u128::from(self.h[3]) * u128::from(s3)
                + u128::from(self.h[4]) * u128::from(s2);
            let mut d2 = u128::from(self.h[0]) * u128::from(self.r[2])
                + u128::from(self.h[1]) * u128::from(self.r[1])
                + u128::from(self.h[2]) * u128::from(self.r[0])
                + u128::from(self.h[3]) * u128::from(s4)
                + u128::from(self.h[4]) * u128::from(s3);
            let mut d3 = u128::from(self.h[0]) * u128::from(self.r[3])
                + u128::from(self.h[1]) * u128::from(self.r[2])
                + u128::from(self.h[2]) * u128::from(self.r[1])
                + u128::from(self.h[3]) * u128::from(self.r[0])
                + u128::from(self.h[4]) * u128::from(s4);
            let mut d4 = u128::from(self.h[0]) * u128::from(self.r[4])
                + u128::from(self.h[1]) * u128::from(self.r[3])
                + u128::from(self.h[2]) * u128::from(self.r[2])
                + u128::from(self.h[3]) * u128::from(self.r[1])
                + u128::from(self.h[4]) * u128::from(self.r[0]);

            let mut c = (d0 >> 26) as u64;
            self.h[0] = (d0 as u64) & 0x03ff_ffff;
            d1 += u128::from(c);
            c = (d1 >> 26) as u64;
            self.h[1] = (d1 as u64) & 0x03ff_ffff;
            d2 += u128::from(c);
            c = (d2 >> 26) as u64;
            self.h[2] = (d2 as u64) & 0x03ff_ffff;
            d3 += u128::from(c);
            c = (d3 >> 26) as u64;
            self.h[3] = (d3 as u64) & 0x03ff_ffff;
            d4 += u128::from(c);
            c = (d4 >> 26) as u64;
            self.h[4] = (d4 as u64) & 0x03ff_ffff;
            self.h[0] += c * 5;
            c = self.h[0] >> 26;
            self.h[0] &= 0x03ff_ffff;
            self.h[1] += c;

            input = &input[16..];
        }
    }

    fn update_padded(&mut self, data: &[u8]) {
        let full_len = (data.len() / 16) * 16;
        if full_len > 0 {
            self.blocks(&data[..full_len], 1);
        }
        let rem = &data[full_len..];
        if !rem.is_empty() {
            let mut block = [0u8; 16];
            block[..rem.len()].copy_from_slice(rem);
            self.blocks(&block, 1);
        }
    }

    fn finalize(mut self) -> [u8; TAG_LEN] {
        let mut c = self.h[1] >> 26;
        self.h[1] &= 0x03ff_ffff;
        self.h[2] += c;
        c = self.h[2] >> 26;
        self.h[2] &= 0x03ff_ffff;
        self.h[3] += c;
        c = self.h[3] >> 26;
        self.h[3] &= 0x03ff_ffff;
        self.h[4] += c;
        c = self.h[4] >> 26;
        self.h[4] &= 0x03ff_ffff;
        self.h[0] += c * 5;
        c = self.h[0] >> 26;
        self.h[0] &= 0x03ff_ffff;
        self.h[1] += c;

        let mut g0 = self.h[0].wrapping_add(5);
        c = g0 >> 26;
        g0 &= 0x03ff_ffff;
        let mut g1 = self.h[1].wrapping_add(c);
        c = g1 >> 26;
        g1 &= 0x03ff_ffff;
        let mut g2 = self.h[2].wrapping_add(c);
        c = g2 >> 26;
        g2 &= 0x03ff_ffff;
        let mut g3 = self.h[3].wrapping_add(c);
        c = g3 >> 26;
        g3 &= 0x03ff_ffff;
        let g4 = self.h[4].wrapping_add(c).wrapping_sub(1 << 26);

        let mut mask = (g4 >> 63).wrapping_sub(1);
        g0 &= mask;
        g1 &= mask;
        g2 &= mask;
        g3 &= mask;
        let g4 = g4 & mask;
        mask = !mask;
        let h0 = (self.h[0] & mask) | g0;
        let h1 = (self.h[1] & mask) | g1;
        let h2 = (self.h[2] & mask) | g2;
        let h3 = (self.h[3] & mask) | g3;
        let h4 = (self.h[4] & mask) | g4;

        let w0 = (h0 | (h1 << 26)) & 0xffff_ffff;
        let w1 = ((h1 >> 6) | (h2 << 20)) & 0xffff_ffff;
        let w2 = ((h2 >> 12) | (h3 << 14)) & 0xffff_ffff;
        let w3 = ((h3 >> 18) | (h4 << 8)) & 0xffff_ffff;

        let mut f = w0 + u64::from(self.s[0]);
        let o0 = f as u32;
        f = w1 + u64::from(self.s[1]) + (f >> 32);
        let o1 = f as u32;
        f = w2 + u64::from(self.s[2]) + (f >> 32);
        let o2 = f as u32;
        f = w3 + u64::from(self.s[3]) + (f >> 32);
        let o3 = f as u32;

        let mut tag = [0u8; TAG_LEN];
        tag[0..4].copy_from_slice(&o0.to_le_bytes());
        tag[4..8].copy_from_slice(&o1.to_le_bytes());
        tag[8..12].copy_from_slice(&o2.to_le_bytes());
        tag[12..16].copy_from_slice(&o3.to_le_bytes());
        tag
    }
}

fn derive_xchacha(key: &[u8; 32], nonce: &[u8; 24]) -> ([u8; 32], [u8; 12], [u8; 32]) {
    let mut head = [0u8; 16];
    head.copy_from_slice(&nonce[0..16]);
    let subkey = hchacha20(key, &head);
    let mut chacha_nonce = [0u8; 12];
    chacha_nonce[4..12].copy_from_slice(&nonce[16..24]);
    let block0 = chacha20_block(&subkey, 0, &chacha_nonce);
    let mut poly_key = [0u8; 32];
    poly_key.copy_from_slice(&block0[0..32]);
    (subkey, chacha_nonce, poly_key)
}

fn poly1305_aead_tag(poly_key: &[u8; 32], aad: &[u8], ciphertext: &[u8]) -> [u8; TAG_LEN] {
    let mut mac = Poly1305::new(poly_key);
    mac.update_padded(aad);
    mac.update_padded(ciphertext);
    let mut lengths = [0u8; 16];
    lengths[0..8].copy_from_slice(&(aad.len() as u64).to_le_bytes());
    lengths[8..16].copy_from_slice(&(ciphertext.len() as u64).to_le_bytes());
    mac.blocks(&lengths, 1);
    mac.finalize()
}

pub fn xchacha20_poly1305_encrypt(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    plaintext: &[u8],
) -> Vec<u8> {
    let (subkey, chacha_nonce, poly_key) = derive_xchacha(key, nonce);
    let mut out = Vec::with_capacity(plaintext.len() + TAG_LEN);
    out.extend_from_slice(plaintext);
    chacha20_xor(&subkey, 1, &chacha_nonce, &mut out);
    let tag = poly1305_aead_tag(&poly_key, aad, &out);
    out.extend_from_slice(&tag);
    out
}

pub fn xchacha20_poly1305_decrypt(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    ciphertext_and_tag: &[u8],
) -> Option<Vec<u8>> {
    if ciphertext_and_tag.len() < TAG_LEN {
        return None;
    }
    let split = ciphertext_and_tag.len() - TAG_LEN;
    let ciphertext = &ciphertext_and_tag[..split];
    let given_tag = &ciphertext_and_tag[split..];
    let (subkey, chacha_nonce, poly_key) = derive_xchacha(key, nonce);
    let expected_tag = poly1305_aead_tag(&poly_key, aad, ciphertext);
    let mut diff = 0u8;
    for (&a, &b) in expected_tag.iter().zip(given_tag.iter()) {
        diff |= a ^ b;
    }
    if diff != 0 {
        return None;
    }
    let mut plain = ciphertext.to_vec();
    chacha20_xor(&subkey, 1, &chacha_nonce, &mut plain);
    Some(plain)
}

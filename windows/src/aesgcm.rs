//! AES-256-GCM 解密（纯 Rust 实现）。
//!
//! 只提供解密方向（open）：WorkBuddy 的 at-rest 凭据字段用 AES-256-GCM 加密，
//! 这里负责把它解开。GCM 的 AAD 由调用方给出（WorkBuddy 用自定义 AAD 绑定用途）。
//!
//! 测试向量由 Python 的 cryptography 生成（见仓库外的验证脚本），保证与
//! 标准实现逐字节一致。

const SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

fn xtime(x: u8) -> u8 {
    (x << 1) ^ (((x >> 7) & 1) * 0x1b)
}

fn sub_word(w: u32) -> u32 {
    let b = w.to_be_bytes();
    u32::from_be_bytes([
        SBOX[b[0] as usize],
        SBOX[b[1] as usize],
        SBOX[b[2] as usize],
        SBOX[b[3] as usize],
    ])
}

/// AES-256 密钥扩展：8 个初始字 + 52 个扩展字 = 60 个字（14 轮）。
fn expand_key_256(key: &[u8; 32]) -> [u32; 60] {
    let mut w = [0u32; 60];
    for i in 0..8 {
        w[i] = u32::from_be_bytes([key[i * 4], key[i * 4 + 1], key[i * 4 + 2], key[i * 4 + 3]]);
    }
    let mut rcon: u8 = 1;
    for i in 8..60 {
        let mut t = w[i - 1];
        if i % 8 == 0 {
            t = sub_word(t.rotate_left(8)) ^ ((rcon as u32) << 24);
            rcon = xtime(rcon);
        } else if i % 8 == 4 {
            t = sub_word(t);
        }
        w[i] = w[i - 8] ^ t;
    }
    w
}

fn add_round_key(s: &mut [u8; 16], rk: &[u32; 60], round: usize) {
    for c in 0..4 {
        let w = rk[round * 4 + c];
        for r in 0..4 {
            s[c * 4 + r] ^= (w >> (24 - 8 * r)) as u8;
        }
    }
}

fn shift_rows(s: &mut [u8; 16]) {
    let old = *s;
    for r in 1..4 {
        for c in 0..4 {
            s[c * 4 + r] = old[((c + r) % 4) * 4 + r];
        }
    }
}

fn mix_columns(s: &mut [u8; 16]) {
    for c in 0..4 {
        let a0 = s[c * 4];
        let a1 = s[c * 4 + 1];
        let a2 = s[c * 4 + 2];
        let a3 = s[c * 4 + 3];
        s[c * 4] = xtime(a0) ^ (xtime(a1) ^ a1) ^ a2 ^ a3;
        s[c * 4 + 1] = a0 ^ xtime(a1) ^ (xtime(a2) ^ a2) ^ a3;
        s[c * 4 + 2] = a0 ^ a1 ^ xtime(a2) ^ (xtime(a3) ^ a3);
        s[c * 4 + 3] = (xtime(a0) ^ a0) ^ a1 ^ a2 ^ xtime(a3);
    }
}

/// AES-256 单块加密（state 按列主序：s[c*4 + r]）。
fn encrypt_block(rk: &[u32; 60], input: &[u8; 16]) -> [u8; 16] {
    let mut s = *input;
    add_round_key(&mut s, rk, 0);
    for round in 1..14 {
        for b in s.iter_mut() {
            *b = SBOX[*b as usize];
        }
        shift_rows(&mut s);
        mix_columns(&mut s);
        add_round_key(&mut s, rk, round);
    }
    for b in s.iter_mut() {
        *b = SBOX[*b as usize];
    }
    shift_rows(&mut s);
    add_round_key(&mut s, rk, 14);
    s
}

/// GF(2^128) 乘法（GHASH 用，大端位序）。
fn gf_mul(x: &[u8; 16], y: &[u8; 16]) -> [u8; 16] {
    let mut z = [0u8; 16];
    let mut v = *y;
    for i in 0..128 {
        if (x[i >> 3] >> (7 - (i & 7))) & 1 == 1 {
            for j in 0..16 {
                z[j] ^= v[j];
            }
        }
        let lsb = v[15] & 1;
        for j in (1..16).rev() {
            v[j] = (v[j] >> 1) | ((v[j - 1] & 1) << 7);
        }
        v[0] >>= 1;
        if lsb == 1 {
            v[0] ^= 0xe1;
        }
    }
    z
}

fn ghash(h: &[u8; 16], parts: &[&[u8]]) -> [u8; 16] {
    let mut y = [0u8; 16];
    for part in parts {
        for chunk in part.chunks(16) {
            let mut blk = [0u8; 16];
            blk[..chunk.len()].copy_from_slice(chunk);
            for i in 0..16 {
                y[i] ^= blk[i];
            }
            y = gf_mul(&y, h);
        }
    }
    y
}

fn inc32(block: &mut [u8; 16]) {
    let n = u32::from_be_bytes([block[12], block[13], block[14], block[15]]).wrapping_add(1);
    block[12] = (n >> 24) as u8;
    block[13] = (n >> 16) as u8;
    block[14] = (n >> 8) as u8;
    block[15] = n as u8;
}

fn ctr_xor(rk: &[u32; 60], counter: &[u8; 16], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut cb = *counter;
    for chunk in data.chunks(16) {
        inc32(&mut cb);
        let ks = encrypt_block(rk, &cb);
        for (i, b) in chunk.iter().enumerate() {
            out.push(b ^ ks[i]);
        }
    }
    out
}

/// AES-256-GCM 解密。
///
/// - `nonce` 固定 12 字节（WorkBuddy 用 12 字节 IV）。
/// - `ct_and_tag` 末尾 16 字节是 GCM 认证标签。
/// - 标签不匹配返回 None（相当于认证失败）。
pub fn gcm_open(key: &[u8; 32], nonce: &[u8], aad: &[u8], ct_and_tag: &[u8]) -> Option<Vec<u8>> {
    if nonce.len() != 12 || ct_and_tag.len() < 16 {
        return None;
    }
    let rk = expand_key_256(key);
    let h = encrypt_block(&rk, &[0u8; 16]);
    let ct = &ct_and_tag[..ct_and_tag.len() - 16];
    let tag = &ct_and_tag[ct_and_tag.len() - 16..];

    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(nonce);
    j0[15] = 1;

    let mut len_block = [0u8; 16];
    len_block[..8].copy_from_slice(&((aad.len() as u64) * 8).to_be_bytes());
    len_block[8..].copy_from_slice(&((ct.len() as u64) * 8).to_be_bytes());

    let s = ghash(&h, &[aad, ct, &len_block]);
    let mask = encrypt_block(&rk, &j0);
    let mut computed = [0u8; 16];
    for i in 0..16 {
        computed[i] = s[i] ^ mask[i];
    }
    let mut diff = 0u8;
    for i in 0..16 {
        diff |= computed[i] ^ tag[i];
    }
    if diff != 0 {
        return None;
    }
    Some(ctr_xor(&rk, &j0, ct))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn to_hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{:02x}", x)).collect()
    }

    #[test]
    fn aes256_block_matches_fips197() {
        let mut key = [0u8; 32];
        for (i, k) in key.iter_mut().enumerate() {
            *k = i as u8;
        }
        let pt = hex("00112233445566778899aabbccddeeff");
        let rk = expand_key_256(&key);
        let mut block = [0u8; 16];
        block.copy_from_slice(&pt);
        let ct = encrypt_block(&rk, &block);
        assert_eq!(to_hex(&ct), "8ea2b7ca516745bfeafc49904b496089");
    }

    #[test]
    fn gcm_open_matches_reference_vector() {
        let key: [u8; 32] = hex("3814e89428a26b15b323ddad8664020e2bf9767c24e88d3005be56b722275907")
            .try_into()
            .unwrap();
        let nonce = hex("77a6237373168e2090c9a3ea");
        let aad = hex("57422d4141440001746573742d616164");
        let ct = hex("d7c0806429af465a07eeefe5aae95efe30ea7d2e11b40c6e5bb59d474bd3f7348d7144ee811e36a61d57acfccf5c781b47856458b4");
        let pt = gcm_open(&key, &nonce, &aad, &ct).expect("解密应成功");
        assert_eq!(
            to_hex(&pt),
            "776f726b62756464792d63726564656e7469616c2d726f756e64747269702de4b8ade69687"
        );
    }

    #[test]
    fn tampered_tag_is_rejected() {
        let key: [u8; 32] = hex("3814e89428a26b15b323ddad8664020e2bf9767c24e88d3005be56b722275907")
            .try_into()
            .unwrap();
        let nonce = hex("77a6237373168e2090c9a3ea");
        let aad = hex("57422d4141440001746573742d616164");
        let mut ct =
            hex("d7c0806429af465a07eeefe5aae95efe30ea7d2e11b40c6e5bb59d474bd3f7348d7144ee811e36a61d57acfccf5c781b47856458b4");
        let last = ct.len() - 1;
        ct[last] ^= 0x01;
        assert!(gcm_open(&key, &nonce, &aad, &ct).is_none());
    }
}

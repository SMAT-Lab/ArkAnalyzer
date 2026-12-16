const MIX: u32 = 0x85ebca6b;
const GOLDEN: u32 = 0x9e3779b9;

pub fn hash_string32(raw: &str) -> u32 {
    let mut h1: u32 = 0xdeadbeef;
    let mut it = raw.encode_utf16().peekable();
    while let Some(c) = it.next() {
        let c = c as u32;
        if (0xd800..=0xdbff).contains(&c) {
            if let Some(&next) = it.peek() {
                let next = next as u32;
                if (0xdc00..=0xdfff).contains(&next) {
                    it.next();
                    let combined = (0x1f << 19) | ((c - 0xd800) << 10) | (next - 0xdc00);
                    h1 = (h1 ^ combined).wrapping_mul(MIX);
                    continue;
                }
            }
        }
        h1 = (h1 ^ c).wrapping_mul(MIX);
    }
    h1 ^= h1 >> 16;
    h1 = h1.wrapping_mul(MIX);
    h1 ^= h1 >> 13;
    h1 = h1.wrapping_mul(MIX);
    h1 ^= h1 >> 16;
    h1
}

pub fn hash_string32_units(units: &[u16]) -> u32 {
    let mut h1: u32 = 0xdeadbeef;
    let mut i = 0;
    while i < units.len() {
        let c = units[i] as u32;
        if (0xd800..=0xdbff).contains(&c) && i + 1 < units.len() {
            let next = units[i + 1] as u32;
            if (0xdc00..=0xdfff).contains(&next) {
                let combined = (0x1f << 19) | ((c - 0xd800) << 10) | (next - 0xdc00);
                h1 = (h1 ^ combined).wrapping_mul(MIX);
                i += 2;
                continue;
            }
        }
        h1 = (h1 ^ c).wrapping_mul(MIX);
        i += 1;
    }
    h1 ^= h1 >> 16;
    h1 = h1.wrapping_mul(MIX);
    h1 ^= h1 >> 13;
    h1 = h1.wrapping_mul(MIX);
    h1 ^= h1 >> 16;
    h1
}

pub fn hash_combine_u32(seed: u32, value: u32) -> u32 {
    let mut h = seed;
    h ^= value.wrapping_mul(GOLDEN);
    h = (h ^ (h >> 16)).wrapping_mul(MIX);
    h ^= h >> 13;
    h
}

pub fn hash_combine_optional_u32(seed: u32, value: Option<u32>) -> u32 {
    match value {
        None => hash_combine_u32(seed, 0),
        Some(v) => hash_combine_u32(hash_combine_u32(seed, 1), v),
    }
}

pub fn hash_combine_optional_string(seed: u32, value: Option<&str>) -> u32 {
    match value {
        Some(s) if !s.is_empty() => hash_combine_u32(hash_combine_u32(seed, 1), hash_string32(s)),
        _ => hash_combine_u32(seed, 0),
    }
}

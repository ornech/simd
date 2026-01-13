use blake3::Hasher;

pub fn hash_bytes(parts: &[&[u8]]) -> String {
    let mut h = Hasher::new();
    for p in parts { h.update(p); }
    h.finalize().to_hex().to_string()
}

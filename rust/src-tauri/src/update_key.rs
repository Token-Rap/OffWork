use ed25519_dalek::VerifyingKey;

pub fn parse(value: &str) -> Result<VerifyingKey, &'static str> {
    let mut bytes = [0; 32];
    hex::decode_to_slice(value, &mut bytes).map_err(|_| "expected 64 hexadecimal digits")?;
    let key = VerifyingKey::from_bytes(&bytes).map_err(|_| "invalid Ed25519 point")?;
    let point = key.to_edwards();
    if point.compress().to_bytes() != bytes {
        return Err("noncanonical Ed25519 point");
    }
    if key.is_weak() || !point.is_torsion_free() {
        return Err("weak Ed25519 point");
    }
    Ok(key)
}

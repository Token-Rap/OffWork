use ed25519_dalek::{Signature, VerifyingKey};

pub fn verify(public_key: &str, manifest: &[u8], signature: &[u8]) -> Result<(), &'static str> {
    let mut raw_key = [0; 32];
    hex::decode_to_slice(public_key, &mut raw_key).map_err(|_| "缺少有效的更新公钥")?;
    let key = VerifyingKey::from_bytes(&raw_key).map_err(|_| "无效的更新公钥")?;
    let sig = Signature::from_slice(signature).map_err(|_| "更新签名格式无效")?;
    key.verify_strict(manifest, &sig)
        .map_err(|_| "更新签名验证失败")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_authentic_bytes() {
        // RFC 8032 section 7.1, TEST 2 (public verification material only).
        let key = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";
        let sig = hex::decode(concat!(
            "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da",
            "085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00"
        ))
        .unwrap();
        assert!(verify(key, b"\x72", &sig).is_ok());
        assert!(verify(key, b"\x73", &sig).is_err());
        assert!(verify(key, b"\x72", &sig[..63]).is_err());
        assert!(verify("", b"\x72", &sig).is_err());
    }
}

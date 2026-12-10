use ed25519_dalek::Signature;
use offwork_core::update::{checksum_for, ReleaseInfo};

pub fn release_checksum(
    public_key: &str,
    release: &ReleaseInfo,
    asset: &str,
    fetch: impl Fn(&str, u64) -> Result<Vec<u8>, String>,
) -> Result<[u8; 32], String> {
    let manifest = fetch(&release.checksums_url, 64 * 1024)?;
    let signature = fetch(&format!("{}.sig", release.checksums_url), 64)?;
    verified_checksum(public_key, &manifest, &signature, &release.tag, asset).map_err(str::to_owned)
}

fn verified_checksum(
    public_key: &str,
    manifest: &[u8],
    signature: &[u8],
    tag: &str,
    asset: &str,
) -> Result<[u8; 32], &'static str> {
    let key = crate::update_key::parse(public_key).map_err(|_| "缺少有效的更新公钥")?;
    let sig = Signature::from_slice(signature).map_err(|_| "更新签名格式无效")?;
    key.verify_strict(manifest, &sig)
        .map_err(|_| "更新签名验证失败")?;
    let manifest = std::str::from_utf8(manifest).map_err(|_| "校验信息格式无效")?;
    if manifest
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("# "))
        != Some(tag)
    {
        return Err("更新签名的版本不匹配");
    }
    checksum_for(manifest, asset).ok_or("新版本缺少校验信息，已取消下载")
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
    const TAG: &str = "v0.6.0";
    const ASSET: &str = "OffWork-Setup.exe";
    const MANIFEST: &[u8] = b"# v0.6.0\n0000000000000000000000000000000000000000000000000000000000000001  OffWork-Setup.exe\n";

    #[test]
    fn signed_checksums_are_bound_to_the_tag_and_asset() {
        // Signed offline using OpenSSL's published ED25519 test fixture (RFC 8032 TEST 1).
        let sig = hex::decode(concat!(
            "a0904aa74283b8dd7b8ac5c60960b488fd4a68aa4da93679bde411ee1a501229",
            "49cd915775bd53a74c02eceb5d4431b31cdb33e3d8f2a0032efc4c7ac6b30f09"
        ))
        .unwrap();
        let mut digest = [0; 32];
        digest[31] = 1;
        assert_eq!(
            verified_checksum(KEY, MANIFEST, &sig, TAG, ASSET),
            Ok(digest)
        );
        assert!(verified_checksum(KEY, MANIFEST, &sig, "v0.7.0", ASSET).is_err());
        assert!(verified_checksum(KEY, MANIFEST, &sig, TAG, "other.exe").is_err());
        let mut tampered = MANIFEST.to_vec();
        tampered[6] = b'7';
        assert!(verified_checksum(KEY, &tampered, &sig, "v0.7.0", ASSET).is_err());
        assert!(verified_checksum(KEY, MANIFEST, &[0; 65], TAG, ASSET).is_err());
        assert!(verified_checksum(KEY, MANIFEST, &[], TAG, ASSET).is_err());
        assert!(verified_checksum("", MANIFEST, &sig, TAG, ASSET).is_err());
        assert!(verified_checksum(&"00".repeat(32), MANIFEST, &sig, TAG, ASSET).is_err());
    }

    #[test]
    fn rejects_noncanonical_public_key_encoding() {
        assert_eq!(
            crate::update_key::parse(&"ff".repeat(32)).unwrap_err(),
            "noncanonical Ed25519 point"
        );
    }

    #[test]
    fn missing_signature_stops_download() {
        let release = ReleaseInfo {
            tag: TAG.into(),
            asset_url: ASSET.into(),
            checksums_url: "SHA256SUMS".into(),
        };
        let result = release_checksum(KEY, &release, ASSET, |url, limit| match url {
            "SHA256SUMS" => Ok(MANIFEST.to_vec()),
            "SHA256SUMS.sig" => {
                assert_eq!(limit, 64);
                Err("HTTP 404".into())
            }
            _ => panic!("unexpected download: {url}"),
        });
        assert_eq!(result, Err("HTTP 404".into()));
    }
}

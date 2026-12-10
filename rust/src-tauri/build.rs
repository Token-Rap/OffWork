#[path = "src/update_key.rs"]
mod update_key;

fn configure_update_key() {
    const CI_VECTOR: &str = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";
    println!("cargo:rerun-if-env-changed=OFFWORK_UPDATE_PUBLIC_KEY");
    println!("cargo:rerun-if-env-changed=GITHUB_EVENT_NAME");
    println!("cargo:rerun-if-changed=src/update_key.rs");
    let key = std::env::var("OFFWORK_UPDATE_PUBLIC_KEY").unwrap_or_default();
    let parsed = update_key::parse(&key);
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        parsed
            .as_ref()
            .expect("release build requires a valid OFFWORK_UPDATE_PUBLIC_KEY");
    }

    // PR smoke tests can use the public RFC 8032 vector. Never trust its
    // published test credentials for updates, including in a local build.
    let embedded = if key.eq_ignore_ascii_case(CI_VECTOR) {
        assert!(
            std::env::var("GITHUB_EVENT_NAME").as_deref() == Ok("pull_request"),
            "the RFC test vector is reserved for pull request checks"
        );
        ""
    } else if parsed.is_err() {
        ""
    } else {
        &key
    };
    println!("cargo:rustc-env=OFFWORK_EMBEDDED_UPDATE_KEY={embedded}");
}

fn main() {
    configure_update_key();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .file("vision.m")
            .flag("-fobjc-arc")
            .compile("vision");
        for framework in ["Vision", "Foundation", "ImageIO"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
        println!("cargo:rerun-if-changed=vision.m");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        cc::Build::new()
            .file("windows_tray.c")
            .file("legacy.c")
            .flag_if_supported("/utf-8")
            .compile("windows_shell");
        for library in ["shell32", "comctl32", "user32"] {
            println!("cargo:rustc-link-lib={library}");
        }
        println!("cargo:rerun-if-changed=windows_tray.c");
        println!("cargo:rerun-if-changed=legacy.c");
    }
    tauri_build::build()
}

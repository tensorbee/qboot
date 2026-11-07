#[path = "../../tools/extractor_bundle.rs"]
mod extractor_bundle;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{env, fs, path::PathBuf};
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let root = manifest
        .parent()
        .and_then(|p| p.parent())
        .ok_or("workspace root is missing")?;
    let target = env::var("TARGET")?;
    let profile = env::var("PROFILE")?;
    let output = PathBuf::from(env::var("OUT_DIR")?);
    for path in [
        "Cargo.toml",
        "Cargo.lock",
        "tools/extractor_bundle.rs",
        "assets",
        "crates/qboot-core/src",
        "crates/qboot-core/Cargo.toml",
        "crates/qboot-model/src",
        "crates/qboot-model/Cargo.toml",
        "crates/qboot-diagram/src",
        "crates/qboot-diagram/Cargo.toml",
        "crates/qboot-extract-worker/src",
        "crates/qboot-extract-worker/Cargo.toml",
    ] {
        println!("cargo:rerun-if-changed={}", root.join(path).display());
    }
    let directory = extractor_bundle::destination(root, &target, &profile)?;
    println!("cargo:rerun-if-changed={}", directory.display());
    let declaration = if directory.exists() {
        let (bytes, sha) = extractor_bundle::validate(root, &target, &profile)?;
        fs::write(output.join("qboot-extract-worker"), bytes)?;
        format!(
            r#"pub const BUNDLED_WORKER: Option<(&[u8], &str)> = Some((include_bytes!(concat!(env!("OUT_DIR"), "/qboot-extract-worker")), "{sha}"));"#
        )
    } else if profile == "debug" {
        println!(
            "cargo:warning=Document worker unavailable in this direct debug build; run cargo xtask extractor first."
        );
        "pub const BUNDLED_WORKER: Option<(&[u8], &str)> = None;".into()
    } else {
        return Err("release worker is missing; run cargo xtask extractor --release before building the app".into());
    };
    fs::write(output.join("extractor_payload.rs"), declaration)?;
    tauri_build::build();
    Ok(())
}

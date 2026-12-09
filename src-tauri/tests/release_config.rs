//! The installer settings promised in contracts/release.md (007, research.md R1).

use std::path::Path;

use serde_json::Value;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).expect("file readable");
    serde_json::from_str(&text).expect("valid JSON")
}

fn cargo_version() -> String {
    let text = std::fs::read_to_string(root().join("Cargo.toml")).expect("Cargo.toml readable");
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package && let Some(rest) = line.strip_prefix("version") {
            let value = rest.trim_start().trim_start_matches('=').trim();
            return value.trim_matches('"').to_owned();
        }
    }
    panic!("no [package] version in Cargo.toml");
}

#[test]
fn installer_is_per_user_nsis_and_refuses_downgrades() {
    let conf = json(&root().join("tauri.conf.json"));
    let bundle = &conf["bundle"];
    assert_eq!(bundle["active"], true);
    assert_eq!(bundle["targets"], serde_json::json!(["nsis"]));
    assert_eq!(bundle["windows"]["allowDowngrades"], false);
    assert_eq!(bundle["windows"]["nsis"]["installMode"], "currentUser");
    // The installer shows the app's icon, not NSIS's default one (1.1.1).
    assert_eq!(bundle["windows"]["nsis"]["installerIcon"], "icons/icon.ico");
    assert_eq!(conf["identifier"], "dev.streamshelf.desktop");
}

#[test]
fn versions_match_across_manifests() {
    let conf = json(&root().join("tauri.conf.json"));
    let package = json(&root().join("..").join("package.json"));
    let tauri = conf["version"].as_str().expect("tauri.conf.json version");
    assert_eq!(tauri, cargo_version(), "tauri.conf.json and Cargo.toml");
    assert_eq!(
        Some(tauri),
        package["version"].as_str(),
        "tauri.conf.json and package.json"
    );
}

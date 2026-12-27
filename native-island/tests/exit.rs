//! A single rich panel exercises WIC/DirectWrite teardown. A valid PNG
//! alone is insufficient: the UI thread must release its factories cleanly.
#![cfg(feature = "qa")]
use std::{fs, process::Command};

#[test]
fn text_panel_exits_normally_after_the_last_frame() {
    let root = std::env::temp_dir().join(format!(
        "island-qa-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let input = root.join("panel.json");
    fs::write(
        &input,
        br#"{"width":480,"height":240,"frames":[{"id":"ink","now":0,"key":1,"surface":"rich"}]}"#,
    )
    .unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_samewave-island"))
        .env("SAMEWAVE_PARITY_RENDERER", "cpu")
        .env("SAMEWAVE_PARITY_EFFECTS", "classic")
        .arg("--render-parity")
        .arg(&input)
        .arg(&root)
        .output()
        .unwrap();
    assert!(root.join("ink.png").is_file());
    assert!(
        run.status.success(),
        "{:?} {}",
        run.status.code(),
        String::from_utf8_lossy(&run.stderr)
    );
    for name in ["panel.json", "renderer.json", "geometry.json", "ink.png"] {
        fs::remove_file(root.join(name)).unwrap();
    }
    fs::remove_dir(root).unwrap();
}

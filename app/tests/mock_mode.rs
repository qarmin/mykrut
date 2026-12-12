//! Runs the real binary in mock mode with a fake HOME and checks that nothing outside the sandbox is touched.

use std::process::Command;

#[test]
fn mock_mode_leaves_the_real_home_untouched_and_cleans_up() {
    let base = std::env::temp_dir().join(format!("mykrut-mock-test-{}", std::process::id()));
    let fake_home = base.join("home");
    std::fs::create_dir_all(&fake_home).unwrap();
    let png = base.join("shot.png");
    let tree = base.join("tree.txt");
    let output = Command::new(env!("CARGO_BIN_EXE_mykrut"))
        .args(["--mock", "--png"])
        .arg(&png)
        .arg("--tree")
        .arg(&tree)
        .env("HOME", &fake_home)
        .env("XDG_CONFIG_HOME", fake_home.join(".config"))
        .env("XDG_DATA_HOME", fake_home.join(".local/share"))
        .env("XDG_CACHE_HOME", fake_home.join(".cache"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(png.exists());
    let tree_text = std::fs::read_to_string(&tree).unwrap();
    assert!(tree_text.contains("MOCK MODE"), "status bar must say MOCK");
    assert!(
        tree_text.contains("Big folder"),
        "mock bookmarks must show in the sidebar"
    );
    let leftovers: Vec<_> = std::fs::read_dir(&fake_home).unwrap().collect();
    assert!(leftovers.is_empty(), "real HOME was touched: {leftovers:?}");
    std::fs::remove_dir_all(&base).unwrap();
}

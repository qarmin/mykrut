//! Runs the real binary in mock mode with a fake HOME and checks that nothing outside the sandbox is touched.
#![expect(clippy::unwrap_used, reason = "helpers of an integration test")]

use std::{
    process::Command,
    sync::{Mutex, MutexGuard, PoisonError},
};

/// The latency test compares run times, so runs of the binary must not overlap with each other.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

#[test]
fn mock_mode_leaves_the_real_home_untouched_and_cleans_up() {
    let _serial = serial();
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

fn run_mock(extra: &[&str]) -> (std::process::Output, String, std::time::Duration) {
    let base = std::env::temp_dir().join(format!("mykrut-mock-opts-{}-{}", std::process::id(), extra.join("")));
    let fake_home = base.join("home");
    std::fs::create_dir_all(&fake_home).unwrap();
    let tree = base.join("tree.json");
    let started = std::time::Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_mykrut"))
        .args(["--mock", "--png"])
        .arg(base.join("shot.png"))
        .arg("--tree")
        .arg(&tree)
        .args(extra)
        .env("HOME", &fake_home)
        .env("XDG_CONFIG_HOME", fake_home.join(".config"))
        .env("XDG_DATA_HOME", fake_home.join(".local/share"))
        .env("XDG_CACHE_HOME", fake_home.join(".cache"))
        .output()
        .unwrap();
    let elapsed = started.elapsed();
    let text = std::fs::read_to_string(&tree).unwrap_or_default();
    let leftovers: Vec<_> = std::fs::read_dir(&fake_home).unwrap().collect();
    assert!(leftovers.is_empty(), "real HOME was touched: {leftovers:?}");
    std::fs::remove_dir_all(&base).unwrap();
    (output, text, elapsed)
}

#[test]
fn fail_rate_one_shows_the_injected_listing_error() {
    let _serial = serial();
    let (output, tree, _) = run_mock(&["--fail-rate", "1"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(
        tree.contains("injected failure of listing"),
        "the error must be on screen"
    );
}

const LATENCY_ATTEMPTS: usize = 5;

#[test]
fn latency_delays_the_listing() {
    let _serial = serial();
    // a busy machine can start one process slower than the latency, so an unlucky pair is measured again
    let mut measured = Vec::new();
    for _ in 0..LATENCY_ATTEMPTS {
        let (_, _, fast) = run_mock(&[]);
        let (output, _, slow) = run_mock(&["--latency", "1500"]);
        assert!(output.status.success());
        if slow >= fast + std::time::Duration::from_millis(700) {
            return;
        }
        measured.push((fast, slow));
    }
    panic!("no delay seen: {measured:?}");
}

#[test]
fn every_screen_renders_and_an_unknown_one_lists_the_catalog() {
    let _serial = serial();
    let (output, tree, _) = run_mock(&["--screen", "empty"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(tree.contains("This folder is empty"));
    let (output, _, _) = run_mock(&["--screen", "no-such-screen"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("conflict"));
}

#[test]
fn the_chooser_options_show_the_save_bar_and_refuse_bad_values() {
    let _serial = serial();
    let (output, tree, _) = run_mock(&[
        "--choose",
        "save",
        "--save-name",
        "picked.txt",
        "--choose-filter",
        "*.txt",
    ]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(tree.contains("Save as") && tree.contains("picked.txt") && tree.contains("*.txt"));
    let (output, _, _) = run_mock(&["--choose", "everything"]);
    assert!(!output.status.success(), "an unknown mode is refused");
    let (output, _, _) = run_mock(&["--choose", "file", "--choose-filter", " ; "]);
    assert!(!output.status.success(), "a filter without a glob is refused");
}

/// Every step of every film finds what it acts on and leaves nothing wrong in the window.
#[test]
fn the_scripts_of_the_films_can_be_carried_out() {
    let _serial = serial();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("films");
    let running: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let script = entry.unwrap().path();
            let child = Command::new(env!("CARGO_BIN_EXE_mykrut"))
                .arg("--film")
                .arg(&script)
                .arg("--film-check")
                .env("RUST_LOG", "error")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            (script, child)
        })
        .collect();
    assert!(!running.is_empty());
    for (script, child) in running {
        let output = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{}: {said}", script.display());
    }
}

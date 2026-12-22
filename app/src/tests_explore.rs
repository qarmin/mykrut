//! Random exploration (`zelazo::test::Explore`) inside a jail: navigation outside the sandbox folder is refused so
//! keys such as Delete and Backspace can never reach real files.
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
};

use zelazo::test::Explore;

use crate::{model::Msg, tests::harness};

thread_local! {
    static JAIL: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

pub fn set_jail(path: Option<PathBuf>) {
    JAIL.with(|j| *j.borrow_mut() = path);
}

pub fn outside_jail(path: &Path) -> bool {
    JAIL.with(|j| j.borrow().as_ref().is_some_and(|jail| !path.starts_with(jail)))
}

fn sandbox(name: &str) -> PathBuf {
    let dir = crate::tests::test_root()
        .join(format!("mykrut-explore-{name}-{}", std::process::id()))
        .join("root");
    let _ = fs::remove_dir_all(dir.parent().unwrap_or(&dir));
    for sub in ["alpha", "beta/deeper", "gamma"] {
        fs::create_dir_all(dir.join(sub)).unwrap();
    }
    for i in 0..40 {
        fs::write(dir.join(format!("file{i:02}.txt")), format!("content {i}")).unwrap();
        fs::write(dir.join("alpha").join(format!("a{i}.log")), b"log").unwrap();
    }
    fs::write(dir.join("archive.tar"), b"not really").unwrap();
    dir
}

fn explore_seed(seed: u64) {
    explore_seed_steps(seed, 150);
}

fn explore_seed_steps(seed: u64, steps: usize) {
    let dir = sandbox(&format!("s{seed}"));
    JAIL.with(|j| *j.borrow_mut() = Some(dir.clone()));
    let mut h = harness(&dir);
    if seed % 2 == 1 {
        h.send(Msg::ToggleView);
    }
    if !seed.is_multiple_of(3) {
        h.send(Msg::ToggleSplit);
    }
    h.settle();
    let plan = Explore::new(seed)
        .steps(steps)
        .blind_percent(0)
        .themes(crate::settings_ui::both_themes())
        .keep_going()
        .max_seconds(60);
    let report = h.explore(&plan).unwrap();
    JAIL.with(|j| *j.borrow_mut() = None);
    let problems = format!("{report:#?}");
    let root = dir.parent().map(Path::to_path_buf).unwrap_or(dir);
    let _ = fs::remove_dir_all(root);
    assert!(report.passed(), "seed {seed}: {}\n{problems}", report.summary());
}

#[test]
fn explorer_finds_no_errors_on_seed_1() {
    explore_seed(1);
}

#[test]
fn explorer_finds_no_errors_on_seed_2() {
    explore_seed(2);
}

#[test]
fn explorer_finds_no_errors_on_seed_3() {
    explore_seed(3);
}

#[test]
#[ignore = "longer exploration over many seeds"]
fn explorer_many_seeds() {
    let number = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<u64>().ok());
    let only = number("EXPLORE_SEED");
    let range = match (number("EXPLORE_FROM"), number("EXPLORE_TO")) {
        (Some(from), Some(to)) => from..to,
        _ => 126..170,
    };
    for seed in only.map_or(range, |s| s..s + 1) {
        explore_seed_steps(seed, 400);
    }
}

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use zelazo::app::{Key, Modifiers};

use crate::{
    menu::Action,
    model::{Dialog, FileManager, Msg},
    script_prompt::ScriptAction,
    spawn::{LAUNCHED, Launch, NEXT_START_FAILS, StartError},
    tests::{fixture, harness},
};

type H = zelazo::test::Harness<FileManager>;

fn executable(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn scripts_fixture(name: &str) -> (PathBuf, PathBuf) {
    let dir = fixture(name);
    let script = executable(&dir, "run.sh", b"#!/bin/sh\necho hi\n");
    executable(&dir, "prog", b"\x7fELF0000");
    (dir, script)
}

fn launched() -> Vec<(Launch, PathBuf)> {
    LAUNCHED.with(std::cell::RefCell::take)
}

fn open(h: &mut H, name: &str) {
    let row = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
        .unwrap();
    h.double_click(format!("t0-row-{row}").as_str()).unwrap();
    h.settle();
}

#[test]
fn opening_a_script_asks_and_each_button_does_what_it_says() {
    let (dir, script) = scripts_fixture("scripts-ask");
    let mut h = harness(&dir);
    launched();
    open(&mut h, "run.sh");
    assert_eq!(h.app().dialog, Some(Dialog::RunScript(script.clone())));
    assert!(launched().is_empty());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("script-terminal").unwrap();
    h.settle();
    assert!(h.app().dialog.is_none());
    assert_eq!(launched(), [(Launch::Terminal, script.clone())]);
    open(&mut h, "run.sh");
    h.click("script-open").unwrap();
    h.settle();
    assert_eq!(launched(), [(Launch::Default, script.clone())]);
    open(&mut h, "run.sh");
    h.click("dialog-ok").unwrap();
    h.settle();
    assert_eq!(launched(), [(Launch::Run, script)]);
    open(&mut h, "run.sh");
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().dialog.is_none());
    assert!(launched().is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn binaries_run_and_documents_open_without_a_question() {
    let (dir, _) = scripts_fixture("scripts-plain");
    let mut h = harness(&dir);
    launched();
    open(&mut h, "prog");
    open(&mut h, "a.txt");
    assert!(h.app().dialog.is_none());
    assert_eq!(
        launched(),
        [(Launch::Run, dir.join("prog")), (Launch::Default, dir.join("a.txt"))]
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_setting_on_the_behavior_page_runs_or_shows_scripts_and_is_saved() {
    let (dir, script) = scripts_fixture("scripts-setting");
    let mut h = harness(&dir);
    launched();
    h.send(Msg::OpenSettings);
    h.settle();
    h.click("set-pages-tab-2").unwrap();
    h.settle();
    h.click("set-scripts-2").unwrap();
    h.settle();
    assert_eq!(h.app().behavior.scripts, ScriptAction::Open);
    assert_eq!(crate::settings::load().executable_scripts, ScriptAction::Open.index());
    h.click("set-scripts-1").unwrap();
    h.settle();
    h.send(Msg::CloseSettings);
    h.settle();
    open(&mut h, "run.sh");
    assert!(h.app().dialog.is_none());
    assert_eq!(launched(), [(Launch::Run, script.clone())]);
    h.send(Msg::SetScriptAction(ScriptAction::Open));
    open(&mut h, "run.sh");
    assert_eq!(launched(), [(Launch::Default, script)]);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn opening_several_files_never_runs_a_script_unasked() {
    let (dir, script) = scripts_fixture("scripts-many");
    let mut h = harness(&dir);
    launched();
    h.send(Msg::SelectAll);
    h.settle();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().dialog.is_none());
    let got = launched();
    assert!(got.contains(&(Launch::Default, script)), "{got:?}");
    assert!(got.contains(&(Launch::Run, dir.join("prog"))), "{got:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_program_that_does_not_start_is_told_in_the_window() {
    let (dir, _) = scripts_fixture("scripts-fail");
    let mut h = harness(&dir);
    launched();
    open(&mut h, "run.sh");
    NEXT_START_FAILS.set(Some(StartError::NoTerminal));
    h.click("script-terminal").unwrap();
    h.settle();
    assert!(h.app().error.as_deref().unwrap().contains("no terminal"));
    h.send(Msg::OpenMenu(200.0, 200.0, None));
    let terminal = h
        .app()
        .menu
        .as_ref()
        .unwrap()
        .actions
        .iter()
        .position(|a| *a == Action::OpenTerminal);
    NEXT_START_FAILS.set(Some(StartError::NoTerminal));
    h.send(Msg::MenuPick(terminal.unwrap()));
    assert!(h.app().error.as_deref().unwrap().contains("no terminal"));
    assert_eq!(launched().last(), Some(&(Launch::Terminal, dir.clone())));
    let missing = StartError::Spawn {
        program: "pkexec".to_owned(),
        source: std::io::ErrorKind::NotFound.into(),
    };
    NEXT_START_FAILS.set(Some(missing));
    h.send(Msg::OpenAsRoot(dir.clone()));
    assert!(h.app().error.as_deref().unwrap().contains("polkit"));
    h.send(Msg::NothingOpens("a.odd".to_owned()));
    h.settle();
    assert!(h.app().error.as_deref().unwrap().contains("a.odd"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

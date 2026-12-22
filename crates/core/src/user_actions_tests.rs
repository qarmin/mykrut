use std::fs;

use super::*;

fn action(body: &str) -> Option<UserAction> {
    UserAction::parse(Path::new("/actions/x.nemo_action"), &format!("[Nemo Action]\n{body}"))
}

fn file(path: &str) -> Target<'_> {
    Target {
        path: Path::new(path),
        is_dir: false,
        mime: None,
    }
}

fn args(command: &Command) -> Vec<String> {
    std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn selection_and_extensions_decide_where_an_action_shows() {
    let images = action("Name=Rotate %N\nExec=rot %F\nSelection=notnone\nExtensions=jpg;PNG;").unwrap();
    assert!(images.applies(&[file("/a/x.JPG"), file("/a/y.png")]));
    assert!(
        !images.applies(&[file("/a/x.jpg"), file("/a/notes.txt")]),
        "every item must fit"
    );
    assert!(!images.applies(&[]));
    assert_eq!(images.label(&[file("/a/x.jpg")]), "Rotate x.jpg");

    let folders = action("Name=F\nExec=f\nSelection=s\nExtensions=dir;").unwrap();
    let dir = Target {
        path: Path::new("/a/sub"),
        is_dir: true,
        mime: None,
    };
    assert!(folders.applies(&[dir]) && !folders.applies(&[file("/a/x")]));
    assert!(!folders.applies(&[dir, dir]), "single only");

    let background = action("Name=B\nExec=b %P\nSelection=none\nExtensions=any;").unwrap();
    assert!(background.applies(&[]) && !background.applies(&[file("/a/x")]));

    let by_mime = action("Name=M\nExec=m\nSelection=any\nMimetypes=image/*;text/plain;").unwrap();
    let typed = |path, mime| Target {
        path: Path::new(path),
        is_dir: false,
        mime: Some(mime),
    };
    assert!(by_mime.applies(&[typed("/a/x", "image/webp"), typed("/a/y", "text/plain")]));
    assert!(!by_mime.applies(&[typed("/a/x", "text/html")]));
    let exactly = action("Name=E\nExec=e\nSelection=2\nExtensions=nodirs;").unwrap();
    assert!(exactly.applies(&[file("/a/x"), file("/a/y")]) && !exactly.applies(&[file("/a/x")]));
}

#[test]
fn inactive_conditional_or_incomplete_actions_are_skipped() {
    assert!(action("Name=A\nExec=a\nSelection=s\nExtensions=any;\nActive=false").is_none());
    assert!(action("Name=A\nExec=a\nSelection=s\nExtensions=any;\nConditions=desktop;").is_none());
    assert!(
        action("Name=A\nExec=a\nSelection=s").is_none(),
        "no extensions nor mimetypes"
    );
    assert!(action("Name=A\nExec=a\nSelection=sometimes\nExtensions=any;").is_none());
    assert!(action("Name=A\nExec=a\nSelection=s\nExtensions=any;\nDependencies=no-such-program-xyz;").is_none());
    assert!(action("Name=A\nExec=a\nSelection=s\nExtensions=any;\nDependencies=sh;").is_some());
    assert!(
        UserAction::parse(
            Path::new("/x"),
            "[Desktop Entry]\nName=A\nExec=a\nSelection=s\nExtensions=any;"
        )
        .is_none()
    );
}

#[test]
fn exec_tokens_expand_into_arguments_without_a_shell() {
    let selected = [PathBuf::from("/a/my photo.jpg"), PathBuf::from("/a/b.png")];
    let current = Path::new("/a");
    let plain = action("Name=A\nExec=<conv.sh> --to \"png files\" %F\nSelection=any\nExtensions=any;").unwrap();
    assert_eq!(
        args(&plain.command(&selected, current).unwrap()),
        ["/actions/conv.sh", "--to", "png files", "/a/my photo.jpg", "/a/b.png"]
    );
    let quoted = action(
        "Name=A\nExec=tool --files=%F --in %P/%N 100%%\nSelection=any\nExtensions=any;\nQuote=double\nSeparator=,",
    )
    .unwrap();
    assert_eq!(
        args(&quoted.command(&selected, current).unwrap()),
        [
            "tool",
            "--files=\"/a/my photo.jpg\",\"/a/b.png\"",
            "--in",
            "/a/my photo.jpg",
            "100%"
        ]
    );
    let uris = action("Name=A\nExec=open %U\nSelection=any\nExtensions=any;").unwrap();
    assert_eq!(
        args(&uris.command(&selected[..1], current).unwrap()),
        ["open", "file:///a/my%20photo.jpg"]
    );
}

#[test]
fn actions_load_from_every_folder_with_the_first_one_winning_a_file_name() {
    let root = crate::test_support::scratch_dir("user-actions");
    let (own, nemo) = (root.join("own"), root.join("nemo"));
    fs::create_dir_all(&own).unwrap();
    fs::create_dir_all(&nemo).unwrap();
    let body = |name: &str| format!("[Nemo Action]\nName={name}\nExec=x\nSelection=any\nExtensions=any;\n");
    fs::write(own.join("same.nemo_action"), body("Mine")).unwrap();
    fs::write(nemo.join("same.nemo_action"), body("Theirs")).unwrap();
    fs::write(nemo.join("other.nemo_action"), body("Another")).unwrap();
    fs::write(nemo.join("readme.txt"), body("Not an action")).unwrap();
    let loaded = load(&[own, nemo, root.join("missing")]);
    let labels: Vec<String> = loaded.iter().map(|a| a.label(&[])).collect();
    assert_eq!(labels, ["Another", "Mine"]);
}

#[test]
fn exec_and_dir_exists_conditions_are_checked_and_others_hide_the_action() {
    use std::os::unix::fs::PermissionsExt;

    let root = crate::test_support::scratch_dir("user-action-conditions");
    let script = root.join("check.sh");
    fs::write(&script, "#!/bin/sh\nexit \"$1\"\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let with = |conditions: &str| {
        UserAction::parse(
            &root.join("a.nemo_action"),
            &format!("[Nemo Action]\nName=A\nExec=a\nSelection=s\nExtensions=any;\nConditions={conditions}"),
        )
        .is_some()
    };
    let dir = root.display();
    assert!(with("exec true;"));
    assert!(!with("exec false;"));
    assert!(with("exec <check.sh 0>;"), "a program beside the action");
    assert!(!with("exec <check.sh 3>;"), "a non-zero exit fails");
    assert!(!with("exec no-such-program-xyz;"));
    assert!(with(&format!("dir_exists {dir};")));
    assert!(!with(&format!("dir_exists {dir}/missing;")));
    assert!(
        !with(&format!("dir_exists {};", script.display())),
        "a file is not a folder"
    );
    assert!(with(&format!("exec true; dir_exists {dir};")), "all must hold");
    assert!(!with(&format!("exec true; dir_exists {dir}/missing;")));
    assert!(!with("exec true;desktop;"), "an unknown condition hides it");
    assert!(!with("removable;") && !with("exec;"));
    assert!(with(";"), "an empty list holds");
    let started = std::time::Instant::now();
    assert!(!with("exec sleep 5;"), "a program that hangs fails");
    assert!(started.elapsed() < std::time::Duration::from_secs(3));
    fs::remove_dir_all(&root).unwrap();
}

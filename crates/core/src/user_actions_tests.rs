use std::fs;

use super::*;

fn action(body: &str) -> Option<UserAction> {
    UserAction::parse(
        Path::new("/actions/x.nemo_action"),
        &format!("[Nemo Action]\n{body}"),
        None,
    )
}

fn scene<'a>(selected: &'a [Target<'a>]) -> Scene<'a> {
    Scene {
        selected,
        current: Path::new("/a"),
        desktop: None,
        removable: &[],
        menu: MenuPlace::Files,
    }
}

/// The arguments `Exec` gives for a photo with a space in its name and `/a/b.png`.
fn command_of(exec: &str, more: &str) -> Vec<String> {
    let selected = [PathBuf::from("/a/my photo.jpg"), PathBuf::from("/a/b.png")];
    let action = action(&format!("Name=A\nExec={exec}\nSelection=any\nExtensions=any;\n{more}")).unwrap();
    args(&action.command(&selected, Path::new("/a")).unwrap())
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
    assert!(images.applies(&scene(&[file("/a/x.JPG"), file("/a/y.png")])));
    assert!(
        !images.applies(&scene(&[file("/a/x.jpg"), file("/a/notes.txt")])),
        "every item must fit"
    );
    assert!(!images.applies(&scene(&[])));
    assert_eq!(images.label(&scene(&[file("/a/x.jpg")])), "Rotate x.jpg");

    let folders = action("Name=F\nExec=f\nSelection=s\nExtensions=dir;").unwrap();
    let dir = Target {
        path: Path::new("/a/sub"),
        is_dir: true,
        mime: None,
    };
    assert!(folders.applies(&scene(&[dir])) && !folders.applies(&scene(&[file("/a/x")])));
    assert!(!folders.applies(&scene(&[dir, dir])), "single only");

    let background = action("Name=B\nExec=b %P\nSelection=none\nExtensions=any;").unwrap();
    assert!(background.applies(&scene(&[])) && !background.applies(&scene(&[file("/a/x")])));

    let by_mime = action("Name=M\nExec=m\nSelection=any\nMimetypes=image/*;text/plain;").unwrap();
    let typed = |path, mime| Target {
        path: Path::new(path),
        is_dir: false,
        mime: Some(mime),
    };
    assert!(by_mime.applies(&scene(&[typed("/a/x", "image/webp"), typed("/a/y", "text/plain")])));
    assert!(!by_mime.applies(&scene(&[typed("/a/x", "text/html")])));
    let exactly = action("Name=E\nExec=e\nSelection=2\nExtensions=nodirs;").unwrap();
    assert!(exactly.applies(&scene(&[file("/a/x"), file("/a/y")])) && !exactly.applies(&scene(&[file("/a/x")])));
}

#[test]
fn inactive_conditional_or_incomplete_actions_are_skipped() {
    assert!(action("Name=A\nExec=a\nSelection=s\nExtensions=any;\nActive=false").is_none());
    assert!(
        action("Name=A\nExec=a\nSelection=s").is_none(),
        "no extensions nor mimetypes"
    );
    assert!(action("Name=A\nExec=a\nSelection=sometimes\nExtensions=any;").is_none());
    assert!(action("Name=A\nExec=a\nSelection=s\nExtensions=any;\nDependencies=no-such-program-xyz;").is_none());
    assert!(action("Name=A\nExec=a\nSelection=s\nExtensions=any;\nDependencies=sh;").is_some());
    let without = |program: &str| {
        action(&format!(
            "Name=A\nExec=a\nSelection=s\nExtensions=any;\nDependencies=!{program};"
        ))
        .is_some()
    };
    assert!(
        without("no-such-program-xyz") && !without("sh"),
        "! turns the check around"
    );
    assert!(
        UserAction::parse(
            Path::new("/x"),
            "[Desktop Entry]\nName=A\nExec=a\nSelection=s\nExtensions=any;",
            None
        )
        .is_none()
    );
}

#[test]
fn exec_tokens_expand_into_arguments_without_a_shell() {
    let photo = "/a/my photo.jpg";
    assert_eq!(
        command_of("<conv.sh> --to \"png files\" %F", ""),
        ["/actions/conv.sh", "--to", "png files", photo, "/a/b.png"]
    );
    assert_eq!(
        command_of("<conv.py -r -g %P %F>", ""),
        ["/actions/conv.py", "-r", "-g", "/a", photo, "/a/b.png"],
        "the arguments may stand inside the brackets"
    );
    assert_eq!(
        command_of("tool %F", "Quote=double"),
        ["tool", photo, "/a/b.png"],
        "the quotes only keep a path together"
    );
    assert_eq!(
        command_of("tool --files=%F --in %P/%N 100%%", "Quote=double\nSeparator=,"),
        [
            "tool",
            "--files=/a/my photo.jpg,/a/b.png",
            "--in",
            "/a/my photo.jpg",
            "100%"
        ]
    );
    assert_eq!(
        command_of("zenity --text \"for '%e' in %p: %F\"", "Quote=single"),
        ["zenity", "--text", "for 'my photo' in a: '/a/my photo.jpg' '/a/b.png'"]
    );
    assert_eq!(
        command_of("open %U", ""),
        ["open", "file:///a/my%20photo.jpg", "file:///a/b.png"]
    );
    assert_eq!(
        command_of(r#"say "a \\"b\\" %z" c\\ d"#, ""),
        ["say", "a \"b\" %z", "c d"]
    );
}

#[test]
fn a_file_name_stays_data_in_the_script_of_a_shell() {
    let script = |script: &str, more: &str| command_of(&format!("sh -c {script}"), more).pop().unwrap();
    assert_eq!(script("\"ls %F | wc\"", ""), "ls '/a/my photo.jpg' '/a/b.png' | wc");
    assert_eq!(script("\"ls '%f'\"", ""), "ls 'my photo.jpg'");
    assert_eq!(
        script("'ls \"%f\" %F'", "Quote=double"),
        "ls \"my photo.jpg\" '/a/my photo.jpg' '/a/b.png'"
    );

    let out = crate::test_support::scratch_dir("user-action-shell");
    let nasty = PathBuf::from("/a/$(touch pwned) `id` \"'; touch pwned; '.txt");
    for quoted in ["%F", "'%F'", "\\\\\"%F\\\\\""] {
        let action = action(&format!(
            "Name=A\nExec=sh -c \"printf %%s {quoted} > out\"\nSelection=any\nExtensions=any;"
        ))
        .unwrap();
        let mut command = action.command(std::slice::from_ref(&nasty), &out).unwrap();
        assert!(command.status().unwrap().success(), "{quoted}");
        assert_eq!(
            fs::read_to_string(out.join("out")).unwrap(),
            nasty.display().to_string(),
            "{quoted}"
        );
        assert!(!out.join("pwned").exists(), "{quoted}");
    }
    fs::remove_dir_all(&out).unwrap();
}

#[test]
fn a_translated_name_terminal_and_the_place_are_read() {
    let body = "[Nemo Action]\nName=Turn %e\nName[pl]=Obr\u{f3}\u{107} %e\nExec=a\nSelection=any\nExtensions=any;\n\
        Terminal=true\nLocations=photos*;!photos-old;\nFiles=*.jpg;\nUriScheme=file\n";
    let parse = |language| UserAction::parse(Path::new("/x.nemo_action"), body, language).unwrap();
    let selected = [file("/a/x.y.jpg")];
    assert_eq!(parse(Some("pl")).label(&scene(&selected)), "Obr\u{f3}\u{107} x.y");
    assert_eq!(parse(Some("de")).label(&scene(&selected)), "Turn x.y");
    let action = parse(None);
    assert!(action.terminal);
    let at = |current: &str, name: &str| {
        action.applies(&Scene {
            current: Path::new(current),
            ..scene(&[file(name)])
        })
    };
    assert!(at("/a/photos 2025", "x.jpg"));
    assert!(!at("/a/photos-old", "x.jpg") && !at("/a", "x.jpg"));
    assert!(!at("/a/photos", "x.png"));
    assert!(!at("/run/user/1/gvfs/sftp:host=nas/photos", "x.jpg"), "another scheme");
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
    let loaded = load(&[own, nemo, root.join("missing")], None);
    let labels: Vec<String> = loaded.iter().map(|a| a.label(&scene(&[]))).collect();
    assert_eq!(labels, ["Another", "Mine"]);
}

#[test]
fn the_sidebar_shows_only_actions_that_ask_for_it() {
    let shown = |conditions: &str| {
        let action = action(&format!(
            "Name=A\nExec=a\nSelection=s\nExtensions=dir;\nConditions={conditions}"
        ))
        .unwrap();
        let folder = Target {
            path: Path::new("/a/b"),
            is_dir: true,
            mime: None,
        };
        [MenuPlace::Files, MenuPlace::Sidebar].map(|menu| {
            action.applies(&Scene {
                menu,
                ..scene(&[folder])
            })
        })
    };
    assert_eq!(shown(""), [true, false]);
    assert_eq!(shown("sidebar-allow;"), [true, true]);
    assert_eq!(shown("sidebar-only;"), [false, true]);
}

#[test]
fn an_icon_is_a_name_or_a_file_that_may_lie_beside_the_action() {
    let icon = |keys: &str| {
        UserAction::parse(
            Path::new("/acts/a.nemo_action"),
            &format!("[Nemo Action]\nName=A\nExec=a\nSelection=s\nExtensions=any;\n{keys}"),
            None,
        )
        .unwrap()
        .icon
    };
    assert_eq!(icon(""), None);
    assert_eq!(
        icon("Icon-Name=edit-copy\nStock-Id=gtk-ok").as_deref(),
        Some("edit-copy")
    );
    assert_eq!(icon("Icon-Name=\nStock-Id=gtk-ok").as_deref(), Some("gtk-ok"));
    assert_eq!(icon("Icon-Name=<art/x.svg>").as_deref(), Some("/acts/art/x.svg"));
}

#[test]
fn conditions_are_checked_and_an_unknown_one_hides_the_action() {
    use std::os::unix::fs::PermissionsExt;

    let root = crate::test_support::scratch_dir("user-action-conditions");
    let script = root.join("check.sh");
    fs::write(&script, "#!/bin/sh\nexit \"$1\"\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let with = |conditions: &str| {
        UserAction::parse(
            &root.join("a.nemo_action"),
            &format!("[Nemo Action]\nName=A\nExec=a\nSelection=s\nExtensions=any;\nConditions={conditions}"),
            None,
        )
        .is_some_and(|action| {
            action.applies(&Scene {
                desktop: Some(Path::new("/desk")),
                removable: &["/media/stick".into()],
                ..scene(&[file("/media/stick")])
            })
        })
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
    assert!(!with("exec true;moonlight;"), "an unknown condition hides it");
    assert!(!with("desktop;"), "another folder is shown");
    assert!(with("removable;sidebar-allow;") && !with("sidebar-only;") && !with("exec;"));
    assert!(!with("gsettings org.example.no-such-schema key;"));
    assert!(with(";"), "an empty list holds");
    let started = std::time::Instant::now();
    assert!(!with("exec sleep 5;"), "a program that hangs fails");
    assert!(started.elapsed() < std::time::Duration::from_secs(3));
    fs::remove_dir_all(&root).unwrap();
}

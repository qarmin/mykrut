//! Thumbnailers installed by other packages, through the calls the application makes; its own process because the XDG
//! directories come from the environment.

use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use mykrut_core::{
    ThumbSize, display_thumbnail,
    thumbnails::{has_thumbnailer, use_thumbnailers},
};

const APP: &str = "mykrut-test";

#[test]
fn a_document_gets_the_thumbnail_of_an_installed_program_and_a_broken_one_is_tried_once() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let root = workspace.join(format!("tmp/test_out/core/installed-{}", std::process::id()));
    let data = root.join("data");
    fs::create_dir_all(data.join("thumbnailers")).unwrap();
    // SAFETY: the only test of this process, and nothing else runs yet.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", &data);
        std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
    }
    let page = imagia::Image::from_u8(300, 400, imagia::ColorType::Rgba, vec![180; 300 * 400 * 4]).unwrap();
    fs::write(root.join("page.png"), page.to_png().unwrap()).unwrap();
    let program = root.join("thumb.sh");
    let script = format!(
        "#!/bin/sh\necho run >> '{0}/runs'\n[ -s \"$1\" ] && cp '{0}/page.png' \"$2\"\n",
        root.display()
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        data.join("thumbnailers/office.thumbnailer"),
        format!(
            "[Thumbnailer Entry]\nExec={} %i %o\nMimeType=application/vnd.oasis.opendocument.text;\n",
            program.display()
        ),
    )
    .unwrap();
    let letter = root.join("letter.odt");
    fs::write(&letter, "text").unwrap();
    let broken = root.join("broken.odt");
    fs::write(&broken, "").unwrap();

    assert!(
        display_thumbnail(&letter, ThumbSize::Normal, APP, 64).is_none(),
        "off until asked for"
    );
    use_thumbnailers(true);
    assert!(has_thumbnailer("application/vnd.oasis.opendocument.text") && !has_thumbnailer("text/plain"));

    for _ in 0..2 {
        let shown = display_thumbnail(&letter, ThumbSize::Normal, APP, 64).unwrap();
        assert_eq!((shown.width(), shown.height()), (48, 64));
        assert!(display_thumbnail(&broken, ThumbSize::Normal, APP, 64).is_none());
    }
    let runs = fs::read_to_string(root.join("runs")).unwrap();
    assert_eq!(
        runs.lines().count(),
        2,
        "one run per file, then the cache and the fail mark"
    );
    fs::remove_dir_all(&root).unwrap();
}

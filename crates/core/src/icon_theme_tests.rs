use std::fs;

use super::*;
use crate::theme_names::{MimeIcons, names_for_logical};

const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"/>"#;

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// `Child` inherits `Parent`; `hicolor` sits in a second base directory.
fn fixture() -> (PathBuf, Vec<PathBuf>) {
    let root = crate::test_support::scratch_dir("icon-theme");
    let (user, system) = (root.join("user"), root.join("system"));
    write(
        &user.join("Child/index.theme"),
        "[Icon Theme]\nName=Child\nInherits=Parent\nDirectories=16x16/places,48x48/places,scalable/places\n\n\
         [16x16/places]\nSize=16\nType=Fixed\n\n[48x48/places]\nSize=48\nType=Fixed\n\n\
         [scalable/places]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\n",
    );
    write(&user.join("Child/16x16/places/folder.png"), "png");
    write(&user.join("Child/48x48/places/folder.png"), "png");
    write(&user.join("Child/scalable/places/folder.svg"), SVG);
    write(
        &system.join("Parent/index.theme"),
        "[Icon Theme]\nName=Parent\nDirectories=32x32/mimetypes\n\n[32x32/mimetypes]\nSize=32\n",
    );
    write(&system.join("Parent/32x32/mimetypes/text-x-generic.svg"), SVG);
    write(&system.join("Parent/32x32/mimetypes/readme.xpm"), "xpm");
    write(
        &system.join("hicolor/index.theme"),
        "[Icon Theme]\nName=Hicolor\nDirectories=48x48/apps\n\n[48x48/apps]\nSize=48\nType=Fixed\n",
    );
    write(&system.join("hicolor/48x48/apps/htop.png"), "png");
    (root, vec![user, system])
}

const BOTH: &[IconFormat] = &[IconFormat::Svg, IconFormat::Png];

#[test]
fn the_chain_follows_inherits_and_ends_with_hicolor() {
    let (_root, bases) = fixture();
    let themes = IconThemes::load("Child", &bases, Vec::new());
    assert_eq!(
        themes.theme_names().collect::<Vec<_>>(),
        ["Child", "Parent", FALLBACK_THEME]
    );
    let missing = IconThemes::load("Nope", &bases, Vec::new());
    assert_eq!(missing.theme_names().collect::<Vec<_>>(), [FALLBACK_THEME]);
}

#[test]
fn a_matching_svg_wins_and_png_sizes_are_picked_by_distance() {
    let (_root, bases) = fixture();
    let themes = IconThemes::load("Child", &bases, Vec::new());
    let found = |size, formats| themes.lookup(&["folder"], size, 1, formats).unwrap();
    assert_eq!(found(16, BOTH).format, IconFormat::Svg);
    assert_eq!(found(100, BOTH).format, IconFormat::Svg);
    assert!(found(16, &[IconFormat::Png]).path.ends_with("16x16/places/folder.png"));
    assert!(found(40, &[IconFormat::Png]).path.ends_with("48x48/places/folder.png"));
    assert!(
        themes.lookup(&["folder"], 1000, 1, BOTH).is_some(),
        "closest when nothing matches"
    );
}

#[test]
fn names_fall_back_in_order_through_parents_hicolor_and_pixmaps() {
    let (root, bases) = fixture();
    write(&root.join("pixmaps/oddity.png"), "png");
    let themes = IconThemes::load("Child", &bases, vec![root.join("pixmaps")]);
    let path = |names: &[&str]| themes.lookup(names, 48, 1, BOTH).map(|f| f.path);
    assert!(
        path(&["text-plain", "text-x-generic"])
            .unwrap()
            .ends_with("Parent/32x32/mimetypes/text-x-generic.svg")
    );
    assert!(path(&["htop"]).unwrap().ends_with("hicolor/48x48/apps/htop.png"));
    assert!(path(&["oddity"]).unwrap().ends_with("pixmaps/oddity.png"));
    assert_eq!(path(&["readme"]), None, "xpm is not drawn");
    assert_eq!(path(&["nothing"]), None);
}

#[test]
fn an_inherits_cycle_terminates() {
    let root = crate::test_support::scratch_dir("icon-cycle");
    write(&root.join("A/index.theme"), "[Icon Theme]\nInherits=B\nDirectories=\n");
    write(&root.join("B/index.theme"), "[Icon Theme]\nInherits=A\nDirectories=\n");
    let themes = IconThemes::load("A", &[root], Vec::new());
    assert_eq!(themes.theme_names().collect::<Vec<_>>(), ["A", "B"]);
}

#[test]
fn the_configured_theme_is_read_from_gtk_kde_and_gtkrc_files() {
    let root = crate::test_support::scratch_dir("icon-config");
    let (config, home) = (root.join("config"), root.join("home"));
    assert_eq!(theme_from_config(&config, Some(&home)), None);
    write(&home.join(".gtkrc-2.0"), "gtk-icon-theme-name=\"Old\"\n");
    assert_eq!(theme_from_config(&config, Some(&home)).as_deref(), Some("Old"));
    write(
        &config.join("kdeglobals"),
        "[General]\nTheme=x\n[Icons]\nTheme=breeze\n",
    );
    assert_eq!(theme_from_config(&config, Some(&home)).as_deref(), Some("breeze"));
    write(
        &config.join("gtk-3.0/settings.ini"),
        "[Settings]\ngtk-icon-theme-name = Papirus\n",
    );
    assert_eq!(theme_from_config(&config, Some(&home)).as_deref(), Some("Papirus"));
}

#[test]
fn mime_names_go_from_specific_to_generic() {
    let root = crate::test_support::scratch_dir("mime-icons");
    write(&root.join("mime/generic-icons"), "application/zip:package-x-generic\n");
    write(&root.join("mime/icons"), "application/x-special:special-icon\n");
    let icons = MimeIcons::load(&[root]);
    assert_eq!(
        icons.names_for_mime("application/zip"),
        ["application-zip", "package-x-generic", "application-x-generic"]
    );
    assert_eq!(
        icons.names_for_mime("application/x-special"),
        ["special-icon", "application-x-special", "application-x-generic"]
    );
    assert_eq!(
        icons.names_for_mime("image/png"),
        ["image-png", "image-x-generic", "application-x-generic"]
    );
    assert_eq!(names_for_logical("folder-home").first(), Some(&"user-home"));
    assert!(names_for_logical("no-such-icon").is_empty());
}

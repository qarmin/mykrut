use std::fs;

use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
};

use crate::{
    i18n::{Language, LanguageChoice},
    model::{FileManager, Msg},
    tests::{fixture, harness},
};

#[test]
fn picking_polish_in_the_settings_translates_menus_and_places_at_once() {
    let dir = fixture("i18n-pick");
    let mut h = harness(&dir);
    assert_eq!(h.text("menubar-2").as_deref(), Some("View"));
    h.press_key(Key::Char(','), Modifiers::CTRL).unwrap();
    h.settle();
    let polish = LanguageChoice::all()
        .position(|c| c == LanguageChoice::Fixed(Language::Polish))
        .unwrap();
    h.click(format!("set-language-{polish}").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().language, LanguageChoice::Fixed(Language::Polish));
    assert_eq!(h.text("set-pages-tab-0").as_deref(), Some("Wygląd"));
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.text("menubar-2").as_deref(), Some("Widok"));
    assert_eq!(h.text("place-0").as_deref(), Some("Katalog domowy"));
    let roots = |h: &Harness<FileManager>| {
        h.app()
            .side_tree
            .rows()
            .iter()
            .map(|row| row.label.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(roots(&h), ["Katalog domowy", "System plików"]);
    h.send(Msg::OpenMenu(320.0, 180.0, Some(0)));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let menu = &h.app().menu.as_ref().unwrap().actions;
    assert!(!menu.is_empty());

    h.send(Msg::SetLanguage(LanguageChoice::System));
    h.settle();
    assert_eq!(h.text("menubar-2").as_deref(), Some("View"));
    assert_eq!(h.text("place-0").as_deref(), Some("Home"));
    assert_eq!(roots(&h), ["Home", "File System"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn status_notes_and_properties_use_the_plural_forms_of_polish() {
    let dir = fixture("i18n-notes");
    fs::write(dir.join("b.txt"), b"bye").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SetLanguage(LanguageChoice::Fixed(Language::Polish)));
    h.send(Msg::SelectAll);
    h.send(Msg::Copy);
    h.settle();
    assert_eq!(h.app().status_note.as_deref(), Some("Skopiowano 3 elementy"));
    h.send(Msg::ShowProperties);
    h.settle();
    let props = h.app().properties.as_ref().unwrap();
    assert_eq!(props.title, "3 elementy");
    assert_eq!(props.rows.first().map(|(_, v)| v.as_str()), Some("1 katalog, 2 pliki"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.send(Msg::SetLanguage(LanguageChoice::System));
    h.send(Msg::Copy);
    h.settle();
    assert_eq!(h.app().status_note.as_deref(), Some("Copied 3 items"));
    fs::remove_dir_all(&dir).unwrap();
}

/// The first string literal of `text` when nothing but white space stands before it.
fn literal(text: &str) -> Option<String> {
    let text = text.trim_start().strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = text.chars();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => out.push(chars.next()?),
            c => out.push(c),
        }
    }
}

#[test]
fn every_text_written_in_a_tr_call_has_a_polish_translation() {
    let catalog = include_str!("../i18n/pl.toml").parse::<toml::Table>().unwrap();
    let plural = catalog["plural"].as_table().unwrap();
    let mut seen = 0;
    let mut missing = Vec::new();
    for file in fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("tests") || path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        let code = source.split("#[cfg(test)]\nmod tests {").next().unwrap();
        for (call, texts) in [("tr(", &catalog), ("trf(", &catalog), ("trn(", plural)] {
            for (at, _) in code.match_indices(call) {
                if code
                    .get(..at)
                    .unwrap()
                    .ends_with(|c: char| c.is_alphanumeric() || c == '_')
                {
                    continue;
                }
                let args = code.get(at + call.len()..).unwrap();
                // the count comes first in `trn`: its text is after the first comma
                let args = if call == "trn(" {
                    args.split_once(',').unwrap().1
                } else {
                    args
                };
                let Some(text) = literal(args) else { continue };
                seen += 1;
                if !texts.contains_key(&text) {
                    missing.push(format!("{name}: {text}"));
                }
            }
        }
    }
    assert!(seen > 300, "{seen} texts found");
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn search_filters_and_reasons_of_failed_devices_are_translated() {
    use mykrut_core::search_filter::{DateFilter, KindFilter, SizeFilter};

    use crate::{
        device_error::DeviceError,
        i18n::{set_language, tr},
    };
    set_language(Language::Polish);
    let ranges = ["16 KB - 1 MB", "1 - 128 MB", "128 MB - 1 GB"];
    let labels = KindFilter::ALL
        .map(KindFilter::label)
        .into_iter()
        .chain(DateFilter::ALL.map(DateFilter::label))
        .chain(SizeFilter::ALL.map(SizeFilter::label))
        .filter(|label| !ranges.contains(label));
    for label in labels {
        assert_ne!(tr(label), label);
    }
    let errors = [
        DeviceError::Busy(Vec::new()),
        DeviceError::Busy(vec!["vlc".to_owned()]),
        DeviceError::NotAllowed,
        DeviceError::Dismissed,
        DeviceError::WrongPassphrase,
        DeviceError::MountedByOther,
        DeviceError::NotSupported,
        DeviceError::NoService,
        DeviceError::NotADevice,
        DeviceError::MockMode,
        DeviceError::GioMissing,
        DeviceError::NoBackend,
        DeviceError::HostUnknown,
        DeviceError::HostUnreachable,
        DeviceError::ConnectionRefused,
        DeviceError::TimedOut,
        DeviceError::MountedWithoutFolder,
        DeviceError::AlreadyMounted,
    ];
    let polish = errors.each_ref().map(DeviceError::text);
    set_language(Language::English);
    for (error, polish) in errors.iter().zip(polish) {
        assert_ne!(error.text(), polish);
    }
}

#[test]
fn applications_and_new_links_are_named_in_polish() {
    crate::i18n::set_language(Language::Polish);
    let app = crate::default_app::DesktopApp {
        id: "viewer.desktop".to_owned(),
        name: "Viewer".to_owned(),
        exec: "viewer %f".to_owned(),
        recommended: true,
        ..Default::default()
    };
    assert_eq!(app.listed_name(Some("other.desktop")), "Viewer (polecana)");
    assert_eq!(app.listed_name(Some(&app.id)), "Viewer (domyślna)");

    let dir = fixture("i18n-link");
    let made = crate::make_link::make_links(&[dir.join("a.txt")], &dir).unwrap();
    assert_eq!(made, [dir.join("Dowiązanie do a.txt")]);
    fs::remove_dir_all(&dir).unwrap();
}

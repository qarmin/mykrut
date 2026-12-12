use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
    pub icon: &'static str,
}

/// Home, the XDG user directories that exist, the trash and the filesystem root.
pub fn standard_places() -> Vec<Place> {
    let candidates = [
        ("Home", dirs::home_dir(), "folder-home"),
        ("Desktop", dirs::desktop_dir(), "folder-desktop"),
        ("Documents", dirs::document_dir(), "folder-documents"),
        ("Downloads", dirs::download_dir(), "folder-downloads"),
        ("Music", dirs::audio_dir(), "folder-music"),
        ("Pictures", dirs::picture_dir(), "folder-pictures"),
        ("Videos", dirs::video_dir(), "folder-videos"),
    ];
    let mut places: Vec<Place> = candidates
        .into_iter()
        .filter_map(|(name, path, icon)| Some(Place { name: name.to_owned(), path: path.filter(|p| p.is_dir())?, icon }))
        .collect();
    if let Some(trash) = mykrut_core::trash_io::trash_files_dir() {
        places.push(Place { name: "Trash".to_owned(), path: trash, icon: "trash" });
    }
    places.push(Place { name: "File System".to_owned(), path: PathBuf::from("/"), icon: "folder" });
    places
}

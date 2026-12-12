use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
}

/// Home, the XDG user directories that exist, and the filesystem root.
pub fn standard_places() -> Vec<Place> {
    let candidates = [
        ("Home", dirs::home_dir()),
        ("Desktop", dirs::desktop_dir()),
        ("Documents", dirs::document_dir()),
        ("Downloads", dirs::download_dir()),
        ("Music", dirs::audio_dir()),
        ("Pictures", dirs::picture_dir()),
        ("Videos", dirs::video_dir()),
    ];
    let mut places: Vec<Place> = candidates
        .into_iter()
        .filter_map(|(name, path)| Some(Place { name: name.to_owned(), path: path.filter(|p| p.is_dir())? }))
        .collect();
    places.push(Place { name: "File System".to_owned(), path: PathBuf::from("/") });
    places
}

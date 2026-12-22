//! "Set as wallpaper" of the item menu, like Nautilus and Nemo: the picture goes to the desktop's own setting (gsettings,
//! xfconf-query, plasma-apply-wallpaperimage or the cosmic-bg config file after `XDG_CURRENT_DESKTOP`). Refused in
//! mock mode.

use std::{fmt::Write, os::unix::ffi::OsStrExt, path::Path, process::Command};

use mykrut_core::FileEntry;

use crate::i18n::tr;

/// Types the desktops' wallpaper code reads.
const WALLPAPER_MIMES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/svg+xml",
    "image/bmp",
    "image/gif",
    "image/tiff",
    "image/jxl",
];
const DESKTOP_VAR: &str = "XDG_CURRENT_DESKTOP";
const GSETTINGS: &str = "gsettings";
const XFCONF_QUERY: &str = "xfconf-query";
const XFCE_CHANNEL: &str = "xfce4-desktop";
/// Every monitor and workspace has its own `.../last-image` property in the XFCE desktop channel.
const XFCE_IMAGE_SUFFIX: &str = "/last-image";
const PLASMA_APPLY: &str = "plasma-apply-wallpaperimage";
/// cosmic-bg reads its cosmic-config entries from files below `~/.config/cosmic`; it watches them.
const COSMIC_BG_DIR: &str = "cosmic/com.system76.CosmicBackground/v1";
const COSMIC_ALL: &str = "all";
const COSMIC_SAME_ON_ALL: &str = "same-on-all";
const COSMIC_SOURCE_FIELD: &str = "source:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    /// GNOME and the desktops reading its keys (Unity, Budgie, Pantheon).
    Gnome,
    Cinnamon,
    Mate,
    Xfce,
    Kde,
    Cosmic,
}

impl Desktop {
    const NAMES: &[(&str, Self)] = &[
        ("gnome", Self::Gnome),
        ("unity", Self::Gnome),
        ("budgie", Self::Gnome),
        ("budgie-desktop", Self::Gnome),
        ("pantheon", Self::Gnome),
        ("x-cinnamon", Self::Cinnamon),
        ("cinnamon", Self::Cinnamon),
        ("mate", Self::Mate),
        ("xfce", Self::Xfce),
        ("kde", Self::Kde),
        ("cosmic", Self::Cosmic),
    ];

    /// The first known name of a colon-separated `XDG_CURRENT_DESKTOP` ("ubuntu:GNOME").
    pub fn parse(value: &str) -> Option<Self> {
        value.split(':').find_map(|name| {
            Self::NAMES
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(name.trim()))
                .map(|&(_, desktop)| desktop)
        })
    }

    #[cfg_attr(test, expect(dead_code, reason = "tests never read the real desktop"))]
    fn current() -> Option<Self> {
        std::env::var(DESKTOP_VAR).ok().as_deref().and_then(Self::parse)
    }
}

/// True for a single file of a type a desktop takes as its wallpaper.
pub fn suits(entry: &FileEntry) -> bool {
    !entry.is_dir() && entry.mime.is_some_and(|mime| WALLPAPER_MIMES.contains(&mime))
}

/// A `file://` URI with every byte outside the unreserved set and `/` percent-encoded, as gsettings keys want it.
pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

/// The commands that set `picture` on a desktop whose setting is a fixed key (all but XFCE, see [`xfce_commands`]).
pub fn commands(desktop: Desktop, picture: &Path) -> Vec<Vec<String>> {
    let gsettings = |schema: &str, key: &str, value: String| {
        vec![
            GSETTINGS.to_owned(),
            "set".to_owned(),
            schema.to_owned(),
            key.to_owned(),
            value,
        ]
    };
    let uri = file_uri(picture);
    let plain = picture.to_string_lossy().into_owned();
    match desktop {
        Desktop::Gnome => vec![
            gsettings("org.gnome.desktop.background", "picture-uri", uri.clone()),
            gsettings("org.gnome.desktop.background", "picture-uri-dark", uri),
        ],
        Desktop::Cinnamon => vec![gsettings("org.cinnamon.desktop.background", "picture-uri", uri)],
        Desktop::Mate => vec![gsettings("org.mate.background", "picture-filename", plain)],
        Desktop::Kde => vec![vec![PLASMA_APPLY.to_owned(), plain]],
        Desktop::Xfce | Desktop::Cosmic => Vec::new(),
    }
}

/// One `xfconf-query` per `.../last-image` property that `xfconf-query -l` listed.
pub fn xfce_commands(listed: &str, picture: &Path) -> Vec<Vec<String>> {
    listed
        .lines()
        .map(str::trim)
        .filter(|property| property.ends_with(XFCE_IMAGE_SUFFIX))
        .map(|property| {
            [XFCONF_QUERY, "-c", XFCE_CHANNEL, "-p", property, "-s"]
                .into_iter()
                .map(str::to_owned)
                .chain([picture.to_string_lossy().into_owned()])
                .collect()
        })
        .collect()
}

/// The cosmic-bg entry for every output showing `picture`: `existing` with only its `source` line replaced, so the
/// scaling and rotation chosen in COSMIC Settings stay, or a fresh entry with the defaults of COSMIC Settings.
pub fn cosmic_entry(existing: Option<&str>, picture: &Path) -> String {
    let escaped = picture.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
    let source = format!("{COSMIC_SOURCE_FIELD} Path(\"{escaped}\"),");
    if let Some(existing) = existing
        && existing
            .lines()
            .any(|l| l.trim_start().starts_with(COSMIC_SOURCE_FIELD))
    {
        return existing
            .lines()
            .map(|line| {
                let field = line.trim_start();
                if field.starts_with(COSMIC_SOURCE_FIELD) {
                    let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
                    format!("{indent}{source}")
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    format!(
        "(\n    output: \"all\",\n    {source}\n    filter_by_theme: true,\n    rotation_frequency: 300,\n    filter_method: \
         Lanczos,\n    scaling_mode: Zoom,\n    sampling_method: Alphanumeric,\n)"
    )
}

#[cfg_attr(test, expect(dead_code, reason = "tests never change the real wallpaper"))]
fn set_cosmic(picture: &Path) -> Result<(), String> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")))
        .ok_or_else(|| tr("This desktop's wallpaper cannot be set from here").to_owned())?;
    let dir = config.join(COSMIC_BG_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let all = dir.join(COSMIC_ALL);
    let existing = std::fs::read_to_string(&all).ok();
    let write = |path: &Path, text: &str| {
        crate::fs_atomic::write_atomic(path, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))
    };
    write(&all, &cosmic_entry(existing.as_deref(), picture))?;
    write(&dir.join(COSMIC_SAME_ON_ALL), "true")
}

/// Pictures `set` would have handed to the desktop: tests never change the real wallpaper. Not thread-local since
/// `set` runs on a worker thread.
#[cfg(test)]
pub static SET: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Makes `picture` the wallpaper; the status bar text of the outcome.
pub fn set(picture: &Path) -> Result<String, String> {
    if crate::mock::is_mock() {
        return Err(tr("MOCK mode: the wallpaper is not changed").to_owned());
    }
    #[cfg(test)]
    {
        SET.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(picture.to_path_buf());
        Ok(tr("Wallpaper set").to_owned())
    }
    #[cfg(not(test))]
    {
        let desktop =
            Desktop::current().ok_or_else(|| tr("This desktop's wallpaper cannot be set from here").to_owned())?;
        if desktop == Desktop::Cosmic {
            set_cosmic(picture)?;
            tracing::info!(?desktop, picture = %picture.display(), "wallpaper set");
            return Ok(tr("Wallpaper set").to_owned());
        }
        let commands = match desktop {
            Desktop::Xfce => xfce_commands(&output(&[XFCONF_QUERY, "-c", XFCE_CHANNEL, "-l"])?, picture),
            other => commands(other, picture),
        };
        if commands.is_empty() {
            return Err(tr("This desktop's wallpaper cannot be set from here").to_owned());
        }
        for command in &commands {
            let args: Vec<&str> = command.iter().map(String::as_str).collect();
            output(&args)?;
        }
        tracing::info!(?desktop, picture = %picture.display(), "wallpaper set");
        Ok(tr("Wallpaper set").to_owned())
    }
}

#[cfg_attr(test, expect(dead_code, reason = "tests never start the desktop tools"))]
fn output(args: &[&str]) -> Result<String, String> {
    let (program, rest) = args.split_first().ok_or_else(String::new)?;
    let out = Command::new(program)
        .args(rest)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_comes_from_the_first_known_name() {
        assert_eq!(Desktop::parse("ubuntu:GNOME"), Some(Desktop::Gnome));
        assert_eq!(Desktop::parse("X-Cinnamon"), Some(Desktop::Cinnamon));
        assert_eq!(Desktop::parse("KDE"), Some(Desktop::Kde));
        assert_eq!(Desktop::parse("XFCE"), Some(Desktop::Xfce));
        assert_eq!(Desktop::parse("COSMIC"), Some(Desktop::Cosmic));
        assert_eq!(Desktop::parse("Hyprland"), None);
        assert_eq!(Desktop::parse(""), None);
    }

    #[test]
    fn gnome_gets_both_uris_with_the_path_encoded() {
        let picture = Path::new("/home/u/Obrazy/zażółć 1.png");
        let gnome = commands(Desktop::Gnome, picture);
        assert_eq!(gnome.len(), 2);
        assert_eq!(gnome[1][3], "picture-uri-dark");
        assert_eq!(gnome[0][4], "file:///home/u/Obrazy/za%C5%BC%C3%B3%C5%82%C4%87%201.png");
        assert_eq!(commands(Desktop::Mate, picture)[0][4], "/home/u/Obrazy/zażółć 1.png");
    }

    #[test]
    fn xfce_sets_every_listed_last_image() {
        let listed = "/backdrop/screen0/monitorHDMI-1/workspace0/last-image\n/backdrop/screen0/monitorHDMI-1/workspace0/image-style\n/backdrop/screen0/monitoreDP-1/workspace0/last-image\n";
        let commands = xfce_commands(listed, Path::new("/p.jpg"));
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[1][4], "/backdrop/screen0/monitoreDP-1/workspace0/last-image");
        assert_eq!(commands[1][6], "/p.jpg");
    }

    #[test]
    fn cosmic_keeps_its_entry_and_changes_only_the_source() {
        let existing = "(\n    output: \"all\",\n    source: Path(\"/usr/share/backgrounds/old.jpg\"),\n    scaling_mode: Fit((0.0, 0.0, 0.0)),\n)";
        let entry = cosmic_entry(Some(existing), Path::new("/home/u/a \"b\".png"));
        assert_eq!(
            entry,
            "(\n    output: \"all\",\n    source: Path(\"/home/u/a \\\"b\\\".png\"),\n    scaling_mode: Fit((0.0, 0.0, 0.0)),\n)"
        );
        let fresh = cosmic_entry(None, Path::new("/p.jpg"));
        assert!(
            fresh.starts_with("(\n    output: \"all\",\n    source: Path(\"/p.jpg\"),"),
            "{fresh}"
        );
        assert!(fresh.contains("scaling_mode: Zoom,"), "{fresh}");
    }
}

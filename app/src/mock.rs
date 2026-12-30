//! Mock mode (`--mock`, `MYKRUT_MOCK=1`, `just mock`): the app runs on a throwaway sandbox tree and never touches real data.
//! The sandbox lives under the system temp dir, HOME and all XDG dirs point into it (settings, bookmarks, trash, thumbnail
//! cache), navigation outside it is refused, and everything that reaches outside the process (opener, device mounting,
//! gio, the system clipboard, launching programs) is disabled. It is removed on exit and rebuilt on the next start.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use imagia::{ColorType, Image};
use mykrut_core::disk_space::DiskSpace;
use tracing::warn;

use crate::devices::{Device, DeviceIcon, DeviceKind};

static ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Options that never run on real data.
/// A settings file the sandbox starts with, for what only a second start shows (a window closed maximized).
const SETTINGS_ENV: &str = "MYKRUT_MOCK_SETTINGS";
const MOCKED_OPTIONS: [&str; 3] = ["--mock", "--screen", "--film"];

pub fn is_mock() -> bool {
    ROOT.get().is_some()
}

pub fn root() -> Option<&'static Path> {
    ROOT.get().map(PathBuf::as_path)
}

pub fn requested() -> bool {
    std::env::args().skip(1).any(|a| MOCKED_OPTIONS.contains(&a.as_str()))
        || std::env::var("MYKRUT_MOCK").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// True when real-world side effects at `path` must be refused.
pub fn outside_sandbox(path: &Path) -> bool {
    root().is_some_and(|root| !path.starts_with(root))
}

/// Must run before any other thread exists (it sets environment variables). `XDG_RUNTIME_DIR` is left alone: the
/// Wayland and D-Bus sockets live there and the window cannot open without it.
pub fn enter() -> std::io::Result<PathBuf> {
    sweep_stale(&std::env::temp_dir());
    let root = std::env::temp_dir().join(format!("mykrut-mock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;
    let huge = crate::mock_images::requested().and_then(|count| match crate::mock_images::ensure(count) {
        Ok(dir) => Some(dir),
        Err(error) => {
            warn!(%error, "huge image folder not made");
            None
        }
    });
    let home = root.join("home").join("user");
    for (name, sub) in [
        ("HOME", ""),
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_CACHE_HOME", ".cache"),
        ("XDG_STATE_HOME", ".local/state"),
    ] {
        let dir = home.join(sub);
        std::fs::create_dir_all(&dir)?;
        // SAFETY: called first thing in main, before any thread is spawned.
        unsafe { std::env::set_var(name, &dir) };
    }
    if let Err(e) = populate(&root, &home) {
        warn!(error = %e, "mock sample tree incomplete");
    }
    if let Some(settings) = std::env::var_os(SETTINGS_ENV) {
        crate::settings::seed(Path::new(&settings))?;
    }
    if let Some(dir) = huge {
        let link = crate::mock_images::link_into(&dir, &home.join("Pictures"));
        let mut store = crate::bookmarks::load();
        store.upsert(crate::mock_images::BOOKMARK_NAME, &link);
        if let Err(error) = crate::bookmarks::save(&store) {
            warn!(%error, "mock bookmarks failed");
        }
    }
    let _ = ROOT.set(root.clone());
    Ok(root)
}

/// Removes sandboxes left behind by killed runs (owner pid no longer alive).
fn sweep_stale(temp: &Path) {
    let Ok(entries) = std::fs::read_dir(temp) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|n| n.strip_prefix("mykrut-mock-"))
            .and_then(|p| p.parse::<u32>().ok())
        else {
            continue;
        };
        if !Path::new("/proc").join(pid.to_string()).exists() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

pub fn cleanup() {
    if let Some(root) = root() {
        let _ = std::fs::remove_dir_all(root);
    }
}

pub fn vault() -> Device {
    Device {
        device: "mock:Vault".to_owned(),
        name: "Vault (mock, encrypted)".to_owned(),
        size: 64_000_000_000,
        kind: DeviceKind::Removable,
        locked: true,
        ..Device::default()
    }
}

pub fn devices() -> Vec<Device> {
    let Some(root) = root() else { return Vec::new() };
    let mounted = |dir: &str, name: &str, size: u64, used_percent: u64| Device {
        device: format!("mock:{dir}"),
        name: name.to_owned(),
        mount: Some(root.join("media").join(dir)),
        size,
        space: Some(DiskSpace {
            free: size / 100 * (100 - used_percent),
            total: size,
        }),
        can_eject: true,
        ..Device::default()
    };
    vec![
        mounted("USB_STICK", "USB_STICK (mock)", 16_000_000_000, 40),
        Device {
            icon: DeviceIcon::Phone,
            ..mounted("Phone", "Mock Phone (MTP)", 128_000_000_000, 93)
        },
        Device {
            device: "mock:Backup".to_owned(),
            name: "Backup disk (mock, not mounted)".to_owned(),
            mount: None,
            size: 2_000_000_000_000,
            kind: DeviceKind::Internal,
            ..Device::default()
        },
        vault(),
        Device {
            can_eject: false,
            kind: DeviceKind::Internal,
            ..mounted("Projects", "Projects disk (mock)", 1_000_000_000_000, 55)
        },
    ]
}

fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)
}

fn text_of(len: usize) -> Vec<u8> {
    "The quick brown fox jumps over the lazy dog.\n"
        .bytes()
        .cycle()
        .take(len)
        .collect()
}

fn gradient(width: u32, height: u32, pattern: u32) -> Option<Image> {
    let mut data = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let (fx, fy) = (x * 255 / width.max(1), y * 255 / height.max(1));
            let px = match pattern % 4 {
                0 => [fx as u8, fy as u8, 128],
                1 => [255 - fx as u8, (fx ^ fy) as u8, fy as u8],
                2 => {
                    let on = ((x / 16) + (y / 16)) % 2 == 0;
                    if on { [230, 230, 60] } else { [40, 60, 160] }
                }
                _ => [fy as u8, 200 - (fy / 2) as u8, fx as u8],
            };
            data.extend_from_slice(&px);
        }
    }
    Image::from_u8(width, height, ColorType::Rgb, data).ok()
}

pub(crate) fn write_image(path: &Path, width: u32, height: u32, pattern: u32) -> std::io::Result<()> {
    let bytes = gradient(width, height, pattern)
        .and_then(|i| i.to_png().ok())
        .unwrap_or_default();
    write(path, &bytes)
}

/// A recently used list of a few sample files, the way GTK applications write it.
fn write_recent(home: &Path) -> std::io::Result<()> {
    let used = [
        ("Documents/notes.txt", "2026-03-02T09:15:00Z"),
        ("Documents/report.csv", "2026-03-01T17:40:00Z"),
        ("Pictures/set/img_003.png", "2026-02-27T12:00:00Z"),
        ("Documents/paper.pdf", "2026-02-20T08:05:00Z"),
    ];
    let marks: String = used.iter().fold(String::new(), |mut acc, (file, at)| {
        let _ = writeln!(
            acc,
            r#"  <bookmark href="file://{}" added="{at}" modified="{at}" visited="{at}"/>"#,
            home.join(file).display()
        );
        acc
    });
    let xbel = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbel version=\"1.0\">\n{marks}</xbel>\n");
    write(&home.join(".local/share/recently-used.xbel"), xbel.as_bytes())
}

pub(crate) fn populate(root: &Path, home: &Path) -> std::io::Result<()> {
    for dir in [
        "Desktop",
        "Documents",
        "Downloads",
        "Music",
        "Videos",
        "Templates",
        "Public",
    ] {
        std::fs::create_dir_all(home.join(dir))?;
    }
    for dir in [
        "etc",
        "usr/share",
        "var/log",
        "tmp",
        "media/USB_STICK",
        "media/Phone/DCIM",
        "media/Backup",
        "media/Projects",
    ] {
        std::fs::create_dir_all(root.join(dir))?;
    }
    write(&root.join("etc/hostname"), b"mock\n")?;
    write(&root.join("media/USB_STICK/readme.txt"), &text_of(300))?;
    write(&root.join("media/Phone/DCIM/IMG_0001.png"), &[])?;
    write_image(&root.join("media/Phone/DCIM/IMG_0002.png"), 640, 480, 1)?;

    let docs = home.join("Documents");
    for (i, name) in [
        "notes.txt",
        "todo.md",
        "report.csv",
        "script.sh",
        "main.rs",
        "config.toml",
        "page.html",
        "data.json",
    ]
    .iter()
    .enumerate()
    {
        write(&docs.join(name), &text_of(200 + i * 3000))?;
    }
    write(
        &docs.join("Zażółć gęślą jaźń - długa nazwa pliku z unicode 日本語 и кириллица.txt"),
        b"unicode\n",
    )?;
    write(&docs.join(format!("very long name {}.txt", "x".repeat(150))), b"long\n")?;
    write(&docs.join(".hidden_config"), b"hidden\n")?;
    std::fs::create_dir_all(docs.join(".hidden_dir"))?;
    write(&docs.join("empty.txt"), b"")?;
    write(&docs.join("paper.pdf"), b"%PDF-1.4 mock\n")?;
    write(&docs.join("song.mp3"), &[0; 2048])?;
    write(&docs.join("clip.mp4"), &[0; 4096])?;
    write(&docs.join("conflict.txt"), b"documents version\n")?;
    write(&home.join("Desktop/conflict.txt"), b"desktop version, longer content\n")?;
    write(&home.join("Desktop/new-name.txt"), &text_of(500))?;
    for level in ["a/b/c/d/e", "projects/alpha/src", "projects/beta/docs"] {
        write(&docs.join(level).join("deep.txt"), b"deep\n")?;
    }
    let readonly = docs.join("readonly.txt");
    write(&readonly, b"read only\n")?;
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&readonly, std::fs::Permissions::from_mode(0o444))?;
        let script = docs.join("script.sh");
        let mut body = b"#!/bin/sh\n".to_vec();
        body.extend(std::fs::read(&script)?);
        write(&script, &body)?;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))?;
    }
    let _ = std::os::unix::fs::symlink("notes.txt", docs.join("link-to-notes"));
    let _ = std::os::unix::fs::symlink("/nonexistent/target", docs.join("broken-link"));

    let pictures = home.join("Pictures");
    let sizes: [(u32, u32); 8] = [
        (1, 1),
        (16, 16),
        (320, 240),
        (240, 320),
        (1920, 1080),
        (1080, 1920),
        (3000, 600),
        (4000, 3000),
    ];
    for (i, (w, h)) in sizes.iter().enumerate() {
        write_image(&pictures.join(format!("gen_{w}x{h}.png")), *w, *h, i as u32)?;
    }
    write(&pictures.join("corrupt.png"), b"\x89PNG\r\n\x1a\nnot really a png")?;
    write(&pictures.join("truncated.jpg"), &[0xff, 0xd8, 0xff, 0xe0, 0, 16])?;
    for i in 0..60 {
        write_image(
            &pictures.join("set").join(format!("img_{i:03}.png")),
            200 + (i % 5) * 40,
            150 + (i % 3) * 50,
            i,
        )?;
    }

    let big = home.join("Downloads").join("big_folder");
    std::fs::create_dir_all(&big)?;
    for i in 0..5000 {
        std::fs::write(
            big.join(format!(
                "file_{i:05}.{}",
                ["txt", "log", "dat", "bin"].get(i % 4).copied().unwrap_or("txt")
            )),
            [b'x'; 16],
        )?;
    }
    write(&home.join("Downloads/big.iso"), &vec![0u8; 8 * 1024 * 1024])?;
    write(&home.join("Downloads/archive_src/a.txt"), b"a\n")?;
    write(&home.join("Downloads/archive_src/b.txt"), b"b\n")?;
    let archive = home.join("Downloads/sample.tar");
    let _ = std::process::Command::new("tar")
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(home.join("Downloads"))
        .arg("archive_src")
        .status();

    let dirs_file: String = [
        "DESKTOP",
        "DOCUMENTS",
        "DOWNLOAD",
        "MUSIC",
        "PICTURES",
        "VIDEOS",
        "TEMPLATES",
        "PUBLICSHARE",
    ]
    .iter()
    .zip([
        "Desktop",
        "Documents",
        "Downloads",
        "Music",
        "Pictures",
        "Videos",
        "Templates",
        "Public",
    ])
    .fold(String::new(), |mut acc, (key, dir)| {
        let _ = writeln!(acc, "XDG_{key}_DIR=\"{}\"", home.join(dir).display());
        acc
    });
    write(&home.join(".config/user-dirs.dirs"), dirs_file.as_bytes())?;
    write_recent(home)?;
    let trashed = home.join("trash-source");
    for name in ["old-report.txt", "deleted-photo.txt", "scratch.md"] {
        write(&trashed.join(name), &text_of(1000))?;
        if let Err(e) = mykrut_core::file_ops::move_to_trash([trashed.join(name)]) {
            warn!(error = %e, "mock trash item failed");
        }
    }
    let _ = std::fs::remove_dir_all(&trashed);

    let mut servers = crate::servers::ServerStore::default();
    servers.remember("sftp://demo@example.org/home/demo");
    servers.remember("smb://nas.local/public");
    if let Err(e) = crate::servers::save(&servers) {
        warn!(error = %e, "mock servers failed");
    }
    let mut store = crate::bookmarks::BookmarkStore::default();
    store.upsert("Projects", &docs.join("projects"));
    store.upsert("Photos set", &pictures.join("set"));
    store.upsert("Big folder", &big);
    if let Err(e) = crate::bookmarks::save(&store) {
        warn!(error = %e, "mock bookmarks failed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_removes_only_dead_pid_sandboxes() {
        let temp = std::env::temp_dir().join(format!("mykrut-sweep-test-{}", std::process::id()));
        let dead = temp.join("mykrut-mock-4294967290");
        let alive = temp.join(format!("mykrut-mock-{}", std::process::id()));
        let other = temp.join("unrelated");
        for d in [&dead, &alive, &other] {
            std::fs::create_dir_all(d).unwrap();
        }
        sweep_stale(&temp);
        assert!(!dead.exists());
        assert!(alive.exists());
        assert!(other.exists());
        let _ = std::fs::remove_dir_all(&temp);
    }
}

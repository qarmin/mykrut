//! An optional huge folder of valid images for mock mode (`MYKRUT_MOCK_IMAGES=30000`, `just run-mock-huge`).
//! The files are made once in the project's `tmp/` and survive the sandbox: a few distinct PNGs hard-linked under many
//! names, so the disk cost is a few KB and a later start only checks the count. The sandbox gets a symlink to it.

use std::path::{Path, PathBuf};

use tracing::warn;

pub const ENV: &str = "MYKRUT_MOCK_IMAGES";
/// Relative to the app crate, so the pool is `tmp/mock/huge-images` of the repository (gitignored).
const POOL_DIR: &str = "../tmp/mock/huge-images";
const SEED_COUNT: u32 = 64;
const LINK_DIR_NAME: &str = "huge_images";
pub const BOOKMARK_NAME: &str = "Huge images";

/// How many images were asked for, if any.
pub fn requested() -> Option<u32> {
    std::env::var(ENV).ok()?.parse().ok().filter(|n| *n > 0)
}

/// The persistent folder of `count` images, made or completed when needed.
pub fn ensure(count: u32) -> std::io::Result<PathBuf> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join(POOL_DIR);
    let dir = base.join(count.to_string());
    std::fs::create_dir_all(&dir)?;
    if std::fs::read_dir(&dir)?.count() as u32 == count {
        return Ok(dir);
    }
    let seeds = base.join("seeds");
    std::fs::create_dir_all(&seeds)?;
    let mut seed_files = Vec::new();
    for i in 0..SEED_COUNT {
        let path = seeds.join(format!("seed_{i}.png"));
        if !path.exists() {
            crate::mock::write_image(&path, 160 + (i % 7) * 40, 120 + (i % 5) * 50, i)?;
        }
        seed_files.push(path);
    }
    for i in 0..count {
        let target = dir.join(format!("image_{i:06}.png"));
        if target.exists() {
            continue;
        }
        if let Some(seed) = seed_files.get(i as usize % seed_files.len()) {
            std::fs::hard_link(seed, &target)?;
        }
    }
    Ok(dir)
}

/// Links the folder into `pictures` and returns the link.
pub fn link_into(dir: &Path, pictures: &Path) -> PathBuf {
    let link = pictures.join(LINK_DIR_NAME);
    if let Err(error) = std::os::unix::fs::symlink(dir, &link) {
        warn!(%error, "huge image folder not linked");
    }
    link
}

//! What a film adds to the mock home folder: photographs worth looking at instead of test patterns.

use std::{
    io,
    path::{Path, PathBuf},
};

use imagia::{ColorType, Image};

type Rgb = [f32; 3];

struct Scene {
    name: &'static str,
    size: (u32, u32),
    /// The sky from its top to the horizon.
    sky: (Rgb, Rgb),
    sun: Rgb,
    /// Where the sun stands, as shares of the picture.
    sun_at: (f32, f32),
    /// The nearest hills; the ones behind fade into the sky.
    hills: Rgb,
}

const LANDSCAPE: (u32, u32) = (720, 480);
const PORTRAIT: (u32, u32) = (480, 640);
const WIDE: (u32, u32) = (800, 400);

const SUN_RADIUS: f32 = 0.07;
const GLOW: f32 = 0.45;
const LAYERS: u8 = 4;
/// Where the farthest hills begin and how far each nearer layer stands below it, as shares of the height.
const HORIZON: f32 = 0.52;
const LAYER_DROP: f32 = 0.12;

const DAY: (Rgb, Rgb) = ([58.0, 126.0, 205.0], [190.0, 222.0, 242.0]);
const DAWN: (Rgb, Rgb) = ([72.0, 82.0, 150.0], [255.0, 186.0, 140.0]);
const DUSK: (Rgb, Rgb) = ([44.0, 34.0, 92.0], [242.0, 112.0, 92.0]);
const NIGHT: (Rgb, Rgb) = ([10.0, 16.0, 42.0], [52.0, 78.0, 128.0]);
const SUN: Rgb = [255.0, 244.0, 206.0];
const MOON: Rgb = [226.0, 232.0, 246.0];
const FOREST: Rgb = [26.0, 74.0, 56.0];
const MEADOW: Rgb = [72.0, 124.0, 52.0];
const SEA: Rgb = [20.0, 74.0, 112.0];
const ROCK: Rgb = [52.0, 44.0, 72.0];
const SAND: Rgb = [170.0, 112.0, 66.0];

const fn scene(
    name: &'static str,
    size: (u32, u32),
    sky: (Rgb, Rgb),
    sun: Rgb,
    sun_at: (f32, f32),
    hills: Rgb,
) -> Scene {
    Scene {
        name,
        size,
        sky,
        sun,
        sun_at,
        hills,
    }
}

const SCENES: &[Scene] = &[
    scene("autumn valley", LANDSCAPE, DAWN, SUN, (0.3, 0.42), SAND),
    scene("bay at noon", WIDE, DAY, SUN, (0.75, 0.2), SEA),
    scene("camp by the lake", LANDSCAPE, NIGHT, MOON, (0.7, 0.24), SEA),
    scene("cliffs", PORTRAIT, DAY, SUN, (0.3, 0.2), ROCK),
    scene("dunes", LANDSCAPE, DAY, SUN, (0.6, 0.3), SAND),
    scene("evening ridge", WIDE, DUSK, SUN, (0.4, 0.44), ROCK),
    scene("first light", LANDSCAPE, DAWN, SUN, (0.62, 0.48), FOREST),
    scene("forest path", PORTRAIT, DAY, SUN, (0.7, 0.26), FOREST),
    scene("full moon", LANDSCAPE, NIGHT, MOON, (0.36, 0.2), ROCK),
    scene("harbour", LANDSCAPE, DUSK, SUN, (0.7, 0.46), SEA),
    scene("hills", WIDE, DAY, SUN, (0.2, 0.24), MEADOW),
    scene("last sun", PORTRAIT, DUSK, SUN, (0.5, 0.45), FOREST),
    scene("meadow", LANDSCAPE, DAY, SUN, (0.8, 0.18), MEADOW),
    scene("mountain pass", LANDSCAPE, DAWN, SUN, (0.45, 0.36), ROCK),
    scene("night coast", WIDE, NIGHT, MOON, (0.2, 0.3), SEA),
    scene("pine ridge", LANDSCAPE, DUSK, SUN, (0.25, 0.4), FOREST),
    scene("red desert", LANDSCAPE, DUSK, SUN, (0.55, 0.36), SAND),
    scene("summer field", LANDSCAPE, DAWN, SUN, (0.7, 0.44), MEADOW),
];

fn mix(from: Rgb, to: Rgb, share: f32) -> Rgb {
    let share = share.clamp(0.0, 1.0);
    let [r, g, b] = from;
    let [to_r, to_g, to_b] = to;
    [r + (to_r - r) * share, g + (to_g - g) * share, b + (to_b - b) * share]
}

/// The height of the top of a layer of hills at `x`, from the top of the picture.
fn ridge(layer: f32, seed: f32, x: f32) -> f32 {
    let wave = |frequency: f32, shift: f32| (x * frequency + shift + seed * (layer + 1.0)).sin();
    let shape = wave(3.1, 0.4) * 0.5 + wave(7.3, 1.9) * 0.3 + wave(17.0, 4.2) * 0.08;
    HORIZON + layer * LAYER_DROP + shape * 0.09
}

fn pixel(scene: &Scene, seed: f32, x: f32, y: f32, aspect: f32) -> Rgb {
    let (top, horizon) = scene.sky;
    for layer in (0..LAYERS).rev().map(f32::from) {
        if y > ridge(layer, seed, x) {
            return mix(horizon, scene.hills, (layer + 1.0) / f32::from(LAYERS));
        }
    }
    let sky = mix(top, horizon, y / HORIZON);
    let away = ((x - scene.sun_at.0) * aspect).hypot(y - scene.sun_at.1);
    if away < SUN_RADIUS {
        return scene.sun;
    }
    mix(scene.sun, sky, 0.45 + 0.55 * (away - SUN_RADIUS) / GLOW)
}

fn picture(scene: &Scene, seed: f32) -> Option<Vec<u8>> {
    let (width, height) = scene.size;
    let aspect = width as f32 / height as f32;
    let data = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x as f32 / width as f32, y as f32 / height as f32)))
        .flat_map(|(x, y)| pixel(scene, seed, x, y, aspect).map(|channel| channel.round() as u8))
        .collect();
    Image::from_u8(width, height, ColorType::Rgb, data).ok()?.to_png().ok()
}

/// Adds the photographs and takes away the one name the fonts of a film have no letters for.
pub fn dress(home: &Path) -> io::Result<()> {
    let photos: PathBuf = home.join("Pictures/Holiday");
    std::fs::create_dir_all(&photos)?;
    for (number, scene) in (1u8..).zip(SCENES) {
        let bytes = picture(scene, f32::from(number)).ok_or_else(|| io::Error::other("a photograph was not made"))?;
        std::fs::write(photos.join(format!("{}.png", scene.name)), bytes)?;
    }
    for entry in std::fs::read_dir(home.join("Documents"))?.flatten() {
        if !entry.file_name().to_string_lossy().is_ascii() {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

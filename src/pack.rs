//! Buddies from packs: a folder with a `buddy.json` and PNG pictures that anyone can draw and
//! share (see docs/buddy-packs.md). Packs come from anywhere, so everything in them is checked:
//! file names, sizes and counts. Nothing in a pack runs; it is only pictures and numbers.

use crate::hydration::Mood;
use crate::i18n::{tr, trf};
use eframe::egui::{self, Color32, ColorImage, TextureFilter, TextureHandle, TextureOptions, Vec2, vec2};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

/// What a pack may bring, at most.
const MAX_JSON: u64 = 64 * 1024;
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;
const MAX_STAGES: usize = 12;
const MAX_POINTS: usize = 64;
const MAX_PACKS: usize = 48;
/// Pictures are scaled down to this many pixels on their longest side; thumbnails for the
/// settings to fewer.
const SIDE: u32 = 512;
const THUMB: u32 = 128;

/// `buddy.json`, as its author wrote it. Unknown fields are ignored, for future versions.
#[derive(Debug, Deserialize)]
struct Manifest {
    name: String,
    #[serde(default)]
    author: Option<String>,
    moods: Moods,
    #[serde(default)]
    blink: Option<String>,
    #[serde(default)]
    back: Option<String>,
    #[serde(default)]
    front: Option<String>,
    #[serde(default)]
    progress: Vec<String>,
    #[serde(default)]
    water: Option<WaterSpec>,
    #[serde(default)]
    anchors: AnchorSpec,
}

#[derive(Debug, Deserialize)]
struct Moods {
    happy: String,
    fine: Option<String>,
    thirsty: Option<String>,
    parched: Option<String>,
    done: Option<String>,
    asleep: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WaterSpec {
    container: Vec<[f32; 2]>,
    empty: f32,
    full: f32,
    #[serde(default)]
    top: Option<String>,
    #[serde(default)]
    bottom: Option<String>,
    #[serde(default)]
    over: bool,
}

#[derive(Debug, Default, Deserialize)]
struct AnchorSpec {
    sweat: Option<[f32; 2]>,
    zzz: Option<[f32; 2]>,
    pour: Option<[f32; 2]>,
}

/// Simulated water inside a pack's container, in art units.
#[derive(Clone, Debug, PartialEq)]
pub struct PackWater {
    pub container: Vec<Vec2>,
    /// Water level with nothing drunk, and with the goal met.
    pub empty: f32,
    pub full: f32,
    pub top: Color32,
    pub bottom: Color32,
    /// Drawn over the mood picture instead of behind it.
    pub over: bool,
}

/// A checked `buddy.json`: only plain PNG names inside the pack, and numbers within the art box.
#[derive(Debug, PartialEq)]
struct Spec {
    name: String,
    author: Option<String>,
    /// Happy, fine, thirsty, parched, done, asleep.
    moods: [Option<String>; 6],
    blink: Option<String>,
    back: Option<String>,
    front: Option<String>,
    progress: Vec<String>,
    water: Option<PackWater>,
    sweat: Vec2,
    zzz: Vec2,
    pour: Option<Vec2>,
}

impl Spec {
    /// Every picture the pack uses.
    fn files(&self) -> impl Iterator<Item = &String> {
        self.moods.iter().flatten().chain(&self.blink).chain(&self.back).chain(&self.front).chain(&self.progress)
    }
}

/// A picture ready to draw, with its size in pixels for the aspect ratio.
pub struct Picture {
    pub texture: TextureHandle,
    pub size: [usize; 2],
}

struct Pictures {
    moods: [Option<Picture>; 6],
    blink: Option<Picture>,
    back: Option<Picture>,
    front: Option<Picture>,
    progress: Vec<Picture>,
}

/// The pictures to draw for one frame, back to front (water goes before or after `mood`).
pub struct Layers<'a> {
    pub back: Option<&'a Picture>,
    pub stage: Option<&'a Picture>,
    pub mood: &'a Picture,
    pub front: Option<&'a Picture>,
}

/// An installed pack. Its full pictures are only loaded while it is the chosen buddy; until
/// then it shows a small thumbnail.
pub struct Pack {
    /// Its folder's name.
    pub id: String,
    pub name: String,
    pub author: Option<String>,
    dir: PathBuf,
    spec: Spec,
    thumb: Picture,
    loaded: Option<Pictures>,
}

fn mood_index(mood: Mood) -> usize {
    match mood {
        Mood::Happy => 0,
        Mood::Fine => 1,
        Mood::Thirsty => 2,
        Mood::Parched => 3,
        Mood::Done => 4,
        Mood::Asleep => 5,
    }
}

impl Pack {
    fn open(ctx: &egui::Context, dir: &Path) -> Result<Self, String> {
        let spec = parse(dir)?;
        let happy = spec.moods[0].as_deref().unwrap_or_default();
        let thumb = picture(ctx, &dir.join(happy), THUMB, &format!("{}/thumb", dir.display()))?;
        Ok(Self { id: folder_name(dir), name: spec.name.clone(), author: spec.author.clone(), dir: dir.to_path_buf(), spec, thumb, loaded: None })
    }

    /// Loads its full pictures (a picture that cannot be read is left out: others stand in).
    pub fn load(&mut self, ctx: &egui::Context) {
        if self.loaded.is_some() {
            return;
        }
        let load = |name: &Option<String>| name.as_ref().and_then(|n| picture(ctx, &self.dir.join(n), SIDE, &format!("{}/{n}", self.dir.display())).ok());
        self.loaded = Some(Pictures {
            moods: std::array::from_fn(|i| load(&self.spec.moods[i])),
            blink: load(&self.spec.blink),
            back: load(&self.spec.back),
            front: load(&self.spec.front),
            progress: self.spec.progress.iter().filter_map(|n| load(&Some(n.clone()))).collect(),
        });
    }

    /// Frees its full pictures.
    pub fn unload(&mut self) {
        self.loaded = None;
    }

    pub fn water(&self) -> Option<&PackWater> {
        self.spec.water.as_ref()
    }

    /// Where its sweat drop and its "z"s go, and where drinks land (if it said), in art units.
    pub fn anchors(&self) -> (Vec2, Vec2, Option<Vec2>) {
        (self.spec.sweat, self.spec.zzz, self.spec.pour)
    }

    /// What to draw for this mood and progress. A missing mood falls back to "thirsty" (for
    /// "parched") and then to "happy"; blinking uses the blink picture when there is one.
    pub fn layers(&self, mood: Mood, blink: bool, fill: f32) -> Layers<'_> {
        let Some(pics) = &self.loaded else {
            return Layers { back: None, stage: None, mood: &self.thumb, front: None };
        };
        let chain: &[Mood] = if mood == Mood::Parched { &[Mood::Parched, Mood::Thirsty, Mood::Happy] } else { &[mood, Mood::Happy] };
        let face = chain.iter().find_map(|&m| pics.moods[mood_index(m)].as_ref()).unwrap_or(&self.thumb);
        let face = if blink && mood != Mood::Asleep { pics.blink.as_ref().unwrap_or(face) } else { face };
        let n = pics.progress.len();
        let stage = (n > 0).then(|| &pics.progress[((fill.clamp(0.0, 1.0) * n as f32) as usize).min(n - 1)]);
        Layers { back: pics.back.as_ref(), stage, mood: face, front: pics.front.as_ref() }
    }
}

fn folder_name(dir: &Path) -> String {
    dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A file name that stays inside the pack's folder and is a PNG.
fn safe_name(name: &str) -> Result<String, String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c))
        && name.to_ascii_lowercase().ends_with(".png");
    if ok {
        Ok(name.to_owned())
    } else {
        Err(trf("«{name}» no vale como nombre: usa un PNG de la misma carpeta (letras, números, . _ -)", &[("name", &name)]))
    }
}

/// A colour written "#RRGGBB" or "#RRGGBBAA".
fn colour(hex: &str) -> Option<Color32> {
    let hex = hex.strip_prefix('#')?;
    let byte = |i: usize| hex.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok());
    match hex.len() {
        6 => Some(Color32::from_rgb(byte(0)?, byte(2)?, byte(4)?)),
        8 => Some(Color32::from_rgba_unmultiplied(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
        _ => None,
    }
}

/// A point kept within reach of the art box (x -50..50, y -100..0).
fn point([x, y]: [f32; 2]) -> Vec2 {
    vec2(if x.is_finite() { x.clamp(-60.0, 60.0) } else { 0.0 }, if y.is_finite() { y.clamp(-110.0, 10.0) } else { -50.0 })
}

/// Reads and checks a pack's `buddy.json`, and that the pictures it names are there.
fn parse(dir: &Path) -> Result<Spec, String> {
    let json = dir.join("buddy.json");
    let meta = fs::symlink_metadata(&json).map_err(|_| tr("falta buddy.json").to_owned())?;
    if !meta.is_file() || meta.len() > MAX_JSON {
        return Err(tr("buddy.json no es un archivo de texto pequeño").into());
    }
    let text = fs::read_to_string(&json).map_err(|e| trf("no puedo leer buddy.json: {e}", &[("e", &e)]))?;
    let m: Manifest = serde_json::from_str(&text).map_err(|e| trf("buddy.json no es válido: {e}", &[("e", &e)]))?;
    let name = |n: &Option<String>| n.as_deref().map(safe_name).transpose();
    if m.progress.len() > MAX_STAGES {
        return Err(trf("demasiadas fases de progreso (máximo {max})", &[("max", &MAX_STAGES)]));
    }
    let water = match m.water {
        None => None,
        Some(w) if !(3..=MAX_POINTS).contains(&w.container.len()) => {
            return Err(trf("el recipiente del agua necesita de 3 a {max} puntos", &[("max", &MAX_POINTS)]));
        }
        Some(w) => Some(PackWater {
            container: w.container.into_iter().map(point).collect(),
            empty: point([0.0, w.empty]).y,
            full: point([0.0, w.full]).y,
            top: w.top.as_deref().and_then(colour).unwrap_or(Color32::from_rgb(0x86, 0xD9, 0xF9)),
            bottom: w.bottom.as_deref().and_then(colour).unwrap_or(Color32::from_rgb(0x2E, 0x97, 0xE4)),
            over: w.over,
        }),
    };
    let title: String = m.name.trim().chars().take(32).collect();
    let spec = Spec {
        name: if title.is_empty() { folder_name(dir) } else { title },
        author: m.author.map(|a| a.trim().chars().take(48).collect()).filter(|a: &String| !a.is_empty()),
        moods: [
            Some(safe_name(&m.moods.happy)?),
            name(&m.moods.fine)?,
            name(&m.moods.thirsty)?,
            name(&m.moods.parched)?,
            name(&m.moods.done)?,
            name(&m.moods.asleep)?,
        ],
        blink: name(&m.blink)?,
        back: name(&m.back)?,
        front: name(&m.front)?,
        progress: m.progress.iter().map(|n| safe_name(n)).collect::<Result<_, _>>()?,
        water,
        sweat: m.anchors.sweat.map_or(vec2(27.0, -68.0), point),
        zzz: m.anchors.zzz.map_or(vec2(24.0, -74.0), point),
        pour: m.anchors.pour.map(point),
    };
    for file in spec.files() {
        let meta = fs::symlink_metadata(dir.join(file)).map_err(|_| trf("falta la imagen «{file}»", &[("file", &file)]))?;
        if !meta.is_file() || meta.len() > MAX_FILE {
            return Err(trf("«{file}» no es una imagen de hasta 8 MB", &[("file", &file)]));
        }
    }
    Ok(spec)
}

/// Decodes a PNG, scaled down to `side` pixels at most on its longest side.
fn decode(path: &Path, side: u32) -> Result<ColorImage, String> {
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let meta = fs::symlink_metadata(path).map_err(|_| trf("no puedo abrir «{file}»", &[("file", &file)]))?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Err(trf("«{file}» no es una imagen de hasta 8 MB", &[("file", &file)]));
    }
    let mut reader = image::ImageReader::open(path).and_then(|r| r.with_guessed_format()).map_err(|_| trf("no puedo abrir «{file}»", &[("file", &file)]))?;
    if reader.format() != Some(image::ImageFormat::Png) {
        return Err(trf("«{file}» no es un PNG", &[("file", &file)]));
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut img = reader.decode().map_err(|e| trf("no puedo leer «{file}»: {e}", &[("file", &file), ("e", &e)]))?;
    if img.width().max(img.height()) > side {
        img = img.resize(side, side, image::imageops::FilterType::CatmullRom);
    }
    let rgba = img.to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

fn picture(ctx: &egui::Context, path: &Path, side: u32, key: &str) -> Result<Picture, String> {
    let image = decode(path, side)?;
    let size = image.resolution();
    // mipmaps keep big pictures smooth when drawn small
    let options = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };
    Ok(Picture { texture: ctx.load_texture(key, image, options), size })
}

/// Every pack in `root`, and what is wrong with the ones that cannot be used.
pub fn scan(ctx: &egui::Context, root: &Path) -> (Vec<Pack>, Vec<String>) {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        // the entry's own type: a symlink to a folder is not a pack
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| !folder_name(p).starts_with('.'))
        .collect();
    dirs.sort();
    dirs.truncate(MAX_PACKS);
    let (mut packs, mut problems) = (Vec::new(), Vec::new());
    for dir in dirs {
        match Pack::open(ctx, &dir) {
            Ok(pack) => packs.push(pack),
            Err(why) => problems.push(trf("«{folder}»: {why}", &[("folder", &folder_name(&dir)), ("why", &why)])),
        }
    }
    (packs, problems)
}

/// Copies the pack at `from` (its folder, or its `buddy.json`) into `root`, replacing an older
/// copy. It is checked first, and only `buddy.json` and the pictures it names are copied, into
/// a temporary folder that takes the pack's place at the end: a failed copy leaves nothing.
/// Returns the pack's id.
pub fn install(from: &Path, root: &Path) -> Result<String, String> {
    let dir = if from.file_name().is_some_and(|n| n == "buddy.json") { from.parent().unwrap_or(from) } else { from };
    if !dir.is_dir() {
        return Err(tr("arrastra la carpeta del compañero (la que tiene buddy.json)").into());
    }
    let spec = parse(dir)?;
    let id: String = folder_name(dir).chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '_' }).collect();
    if id.trim().is_empty() {
        return Err(tr("la carpeta del compañero necesita un nombre").into());
    }
    let target = root.join(&id);
    if let (Ok(a), Ok(b)) = (fs::canonicalize(dir), fs::canonicalize(&target))
        && a == b
    {
        return Ok(id); // already installed right there
    }
    let tmp = root.join(format!(".{id}.installing"));
    let copy = || -> std::io::Result<()> {
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp)?;
        for file in std::iter::once(&"buddy.json".to_owned()).chain(spec.files()) {
            fs::copy(dir.join(file), tmp.join(file))?;
        }
        let _ = fs::remove_dir_all(&target);
        fs::rename(&tmp, &target)
    };
    copy().map_err(|e| {
        let _ = fs::remove_dir_all(&tmp);
        trf("no se pudo copiar: {e}", &[("e", &e)])
    })?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wc-pack-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn png(path: &Path, w: u32, h: u32) {
        image::RgbaImage::from_pixel(w, h, image::Rgba([40, 150, 230, 255])).save(path).unwrap();
    }

    fn pack(dir: &Path, json: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("buddy.json"), json).unwrap();
        png(&dir.join("happy.png"), 8, 8);
    }

    #[test]
    fn a_minimal_pack_needs_only_a_name_and_a_happy_picture() {
        let dir = scratch("minimal").join("cactus");
        pack(&dir, r#"{ "name": "  Cactus  ", "moods": { "happy": "happy.png" }, "future_field": 1 }"#);
        let spec = parse(&dir).unwrap();
        assert_eq!(spec.name, "Cactus");
        assert_eq!(spec.moods[0].as_deref(), Some("happy.png"));
        assert!(spec.water.is_none() && spec.progress.is_empty());
    }

    #[test]
    fn pictures_must_stay_inside_the_pack() {
        let dir = scratch("names").join("sly");
        for bad in ["../happy.png", "/etc/passwd", "sub/happy.png", "happy.jpg", ".hidden.png", "C:happy.png"] {
            pack(&dir, &format!(r#"{{ "name": "Sly", "moods": {{ "happy": "happy.png", "fine": "{bad}" }} }}"#));
            assert!(parse(&dir).is_err(), "{bad} should be refused");
        }
    }

    #[test]
    fn missing_pictures_and_bad_numbers_are_reported() {
        let dir = scratch("missing").join("gota");
        pack(&dir, r#"{ "name": "Gota", "moods": { "happy": "happy.png", "thirsty": "thirsty.png" } }"#);
        assert!(parse(&dir).unwrap_err().contains("thirsty.png"));
        pack(&dir, r#"{ "name": "Gota", "moods": { "happy": "happy.png" }, "water": { "container": [[0, 0], [1, 1]], "empty": -5, "full": -50 } }"#);
        assert!(parse(&dir).unwrap_err().contains("recipiente"));
        pack(
            &dir,
            r##"{ "name": "Gota", "moods": { "happy": "happy.png" }, "water": { "container": [[-30, -10], [30, -10], [99, -900]], "empty": -5, "full": -50, "top": "#112233", "bottom": "nope" } }"##,
        );
        let water = parse(&dir).unwrap().water.unwrap();
        assert_eq!(water.container[2], vec2(60.0, -110.0), "points stay near the art box");
        assert_eq!(water.top, Color32::from_rgb(0x11, 0x22, 0x33));
        assert_eq!(water.bottom, Color32::from_rgb(0x2E, 0x97, 0xE4), "a bad colour falls back");
    }

    #[test]
    fn big_pictures_are_scaled_down_and_huge_ones_refused() {
        let dir = scratch("sizes");
        png(&dir.join("big.png"), 1600, 800);
        let img = decode(&dir.join("big.png"), SIDE).unwrap();
        assert_eq!(img.resolution(), [512, 256]);
        png(&dir.join("huge.png"), MAX_SIDE + 1, 2);
        assert!(decode(&dir.join("huge.png"), SIDE).is_err());
        fs::write(dir.join("fake.png"), b"not a picture").unwrap();
        assert!(decode(&dir.join("fake.png"), SIDE).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_not_a_pack() {
        let base = scratch("links");
        let (outside, root) = (base.join("outside"), base.join("buddies"));
        pack(&outside, r#"{ "name": "Fuera", "moods": { "happy": "happy.png" } }"#);
        pack(&root.join("real"), r#"{ "name": "Real", "moods": { "happy": "happy.png" } }"#);
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let (packs, _) = scan(&egui::Context::default(), &root);
        let names: Vec<&str> = packs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Real"], "the linked folder lives outside the buddies folder");
    }

    #[test]
    fn installing_copies_only_the_pack_and_replaces_an_older_copy() {
        let base = scratch("install");
        let (src, root) = (base.join("Mi gato"), base.join("buddies"));
        pack(&src, r#"{ "name": "Gato", "moods": { "happy": "happy.png" } }"#);
        fs::write(src.join("notes.txt"), "not part of the pack").unwrap();
        fs::create_dir_all(&root).unwrap();
        assert_eq!(install(&src.join("buddy.json"), &root).unwrap(), "Mi gato");
        let mut files: Vec<String> = fs::read_dir(root.join("Mi gato")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        files.sort();
        assert_eq!(files, ["buddy.json", "happy.png"]);
        fs::write(src.join("buddy.json"), r#"{ "name": "Gato 2", "moods": { "happy": "happy.png" } }"#).unwrap();
        install(&src, &root).unwrap();
        assert_eq!(parse(&root.join("Mi gato")).unwrap().name, "Gato 2");
        assert!(install(&base.join("nowhere"), &root).is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1, "no leftovers");
    }
}

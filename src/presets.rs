//! Factory presets built into EMILIE and also distributed as `.preset` TOML files
//! in `presets/<Category>/` for host browsers. Generated list in `preset_files.rs`.

use crate::dsp::maestro::{NUM_SCENES, SCENE_CHANNELS, Scene, SceneBank};

pub struct Preset {
    pub name: String,
    pub category: String,
    pub comment: String,
    /// `(parameter_key, plain_value)` pairs.
    pub values: Vec<(String, f64)>,
    /// Bespoke 4-scene musical trajectory arc for this preset.
    pub scenes: SceneBank,
}

include!("preset_files.rs");

fn parse_scene_vec(raw: &str) -> Option<Scene> {
    let inner = raw.trim().strip_prefix('[')?.strip_suffix(']')?;
    let mut arr = [0.5f32; SCENE_CHANNELS];
    let mut count = 0usize;
    for part in inner.split(',') {
        if count >= SCENE_CHANNELS {
            return None;
        }
        arr[count] = part.trim().parse::<f32>().ok()?.clamp(0.0, 1.0);
        count += 1;
    }
    if count == SCENE_CHANNELS { Some(Scene::new(arr)) } else { None }
}

pub fn parse(text: &str) -> Preset {
    let mut p = Preset { name: String::new(), category: String::new(), comment: String::new(), values: Vec::new(), scenes: SceneBank::default() };
    #[derive(PartialEq, Eq)]
    enum Section {
        Header,
        Params,
        Scenes,
    }
    let mut sec = Section::Header;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            sec = match line {
                "[params]" => Section::Params,
                "[scenes]" => Section::Scenes,
                _ => Section::Header,
            };
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match sec {
            Section::Header => {
                let s = v.trim_matches('"').to_string();
                match k {
                    "name" => p.name = s,
                    "category" => p.category = s,
                    "comment" => p.comment = s,
                    _ => {}
                }
            }
            Section::Params => {
                if let Ok(x) = v.parse::<f64>() {
                    p.values.push((k.to_string(), x));
                }
            }
            Section::Scenes => {
                let idx = match k {
                    "a" => Some(0),
                    "b" => Some(1),
                    "c" => Some(2),
                    "d" => Some(3),
                    _ => None,
                };
                if let (Some(i), Some(sc)) = (idx, parse_scene_vec(v))
                    && i < NUM_SCENES
                {
                    p.scenes.scenes[i] = sc;
                }
            }
        }
    }
    p
}

/// All 12 factory presets, in display order.
pub fn library() -> &'static [Preset] {
    static LIB: std::sync::OnceLock<Vec<Preset>> = std::sync::OnceLock::new();
    LIB.get_or_init(|| FILES.iter().map(|t| parse(t)).collect())
}

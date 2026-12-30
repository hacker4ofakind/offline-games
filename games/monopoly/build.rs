//! Embeds whatever sound effects exist in `assets/sounds/` into the binary,
//! so the finished .exe is fully self-contained. Missing sounds are simply
//! silent at runtime.

use std::env;
use std::fs;
use std::path::PathBuf;

const SOUND_NAMES: &[&str] = &[
    "click", "roll", "coins", "level_up", "win", "lose", "alarm", "move", "card", "build",
    "cash_in", "jail", "bankrupt", "deal",
];
const EXTENSIONS: &[&str] = &["wav", "mp3", "ogg", "flac"];

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = manifest.join("assets").join("sounds");
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut found: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let (Some(stem), Some(ext)) = (
                path.file_stem().and_then(|s| s.to_str()),
                path.extension().and_then(|s| s.to_str()),
            ) else {
                continue;
            };
            let stem = stem.to_ascii_lowercase();
            let ext = ext.to_ascii_lowercase();
            if SOUND_NAMES.contains(&stem.as_str())
                && EXTENSIONS.contains(&ext.as_str())
                && !found.iter().any(|(s, _)| *s == stem)
            {
                println!("cargo:rerun-if-changed={}", path.display());
                found.push((stem, path));
            }
        }
    }
    found.sort();

    let mut out = String::from("pub static EMBEDDED_SOUNDS: &[(&str, &[u8])] = &[\n");
    for (name, path) in &found {
        out.push_str(&format!(
            "    ({name:?}, include_bytes!({:?})),\n",
            path.display().to_string()
        ));
    }
    out.push_str("];\n");

    let out_path = PathBuf::from(env::var("OUT_DIR").unwrap()).join("embedded_sounds.rs");
    fs::write(out_path, out).unwrap();
}
